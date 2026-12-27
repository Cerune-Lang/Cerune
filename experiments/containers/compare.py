"""Compare a pinned Cerune kit in minimal Linux environments, optionally with local linkers."""

import argparse
import json
import struct
import subprocess
import sys
import tarfile
from pathlib import Path

import checks
import engine
import object_pair
import projects
from checks import expect
from engine import sha

ROOT = Path(__file__).resolve().parents[2]
PROBE_C = ("tests/fixtures/ffi/probe.c", "src/runtime/ffi/abi/cerune_ffi_bytes_v1.h",
           "src/runtime/ffi/abi/cerune_ffi_notify_v1.h")


def source(name):
    return projects.read_input(ROOT, name).replace(b"\r\n", b"\n")


def fixtures():
    math = source("examples/ffi/math.linux.example.json")
    absent = json.loads(math)
    absent["functions"][0]["library"] = "/work/missing.so"
    return {
        "generic.ceru": source("examples/generic_functions.ceru"),
        "calls.ceru": source("examples/ir_stages/native_calls.ceru"),
        "stop.ceru": source("examples/runtime_failures/function_division.ceru"),
        "hypot.ceru": source("examples/ffi/hypot.ceru"),
        "math.json": math,
        "absent.json": json.dumps(absent).encode(),
    }


def bindings():
    functions = [
        {"name": name, "symbol": name, "abi": "C", "parameters": args, "result": result}
        for name, args, result in (
            ("mixed", ["i8", "u16", "i32", "u64", "f32", "f64"], "f64"),
            ("mark", [], "void"), ("count_calls", [], "u64"),
        )
    ]
    functions.extend([
        {"name": "full", "symbol": "copy_buffer", "abi": "cerune-buffer-v1"},
        {"name": "partial", "symbol": "copy_owned", "abi": "cerune-owned-v1",
         "context": "partial", "release": "release_output"},
    ])
    for function in functions:
        function["library"] = "/work/libprobe.so"
    return {
        "bindings.json": json.dumps({"schema": "cerune-ffi-v1", "functions": functions}).encode(),
        "mixed.ceru": source("examples/ffi/mixed.ceru"),
        "bytes.ceru": source("examples/ffi/bytes.ceru"),
    }


def script(name):
    return source("experiments/containers/" + name).decode("utf-8")


def hashes(files):
    return {name: sha(data) for name, data in files.items()}


def linked(name, image, emitted, kit, probe, ubuntu):
    build = {k: emitted[k] for k in ("program.c", "program.s", "program.o")}
    if name != "alpine":
        build.update(probe)
    out = engine.run(image, build, script("link.sh"), name + " link")
    stock = engine.BASES[name]
    record = {"image_id": image, "gcc": out["gcc"].decode().strip(), "ld": out["ld"].decode().strip()}
    files = {}
    for key in checks.LINKED:
        loader = out[key + ".loader"].decode().strip()
        expect(loader, checks.MUSL if name == "alpine" else checks.GNU, key + " loader")
        expect(checks.interpreter(out[key]), loader, key + " PT_INTERP")
        libs = out[key + ".libs"].decode().splitlines()
        if not libs:
            raise ValueError("Missing dynamic dependencies")
        record[key] = {"loader": loader, "needed": libs, "sha256": sha(out[key])}
        files["bin/" + key] = out[key]
    if name == "ubuntu":
        ubuntu = out["from-obj"]
    files["bin/ubuntu"] = ubuntu
    job = script("execute.sh")
    if name != "alpine":
        files.update({"cerune": kit, "libprobe.so": out["libprobe.so"], **bindings()})
        job += script("routes.sh")
    ran = engine.run(stock, files, job, name + " execute")
    for key in checks.LINKED:
        expect(ran[key], checks.NORMAL, name + " " + key)
        record[key]["stdout_sha256"] = sha(ran[key])
    if name == "alpine":
        expect((ran["status"], ran["ubuntu"]), (b"127\n", b""), "GNU executable on Alpine")
    else:
        expect((ran["status"], ran["ubuntu"]), (b"0\n", checks.NORMAL), "GNU executable")
        record["probe_sha256"] = sha(out["libprobe.so"])
        record["ffi"] = {case: checks.ffi(ran, case, files[case + ".ceru"]) for case in ("mixed", "bytes")}
    record["ubuntu_executable"] = {"sha256": sha(ubuntu), "exit": int(ran["status"])}
    return record, ubuntu


def compare(archive, root, builders, version, pair_root=None):
    kit = engine.compiler(archive)
    expect(checks.interpreter(kit), checks.GNU, "kit interpreter")
    inputs = fixtures()
    job = script("probe.sh") + script("routes.sh")
    if root:
        inputs.update(projects.collect(root))
        inputs.update(projects.array_inputs(inputs["apps/Paletta/Cerune.test.toml"]))
        job += "echo stage=projects >&3\n" + projects.SCRIPT
    records = {}
    report = {"schema": "cerune-linux-comparison-v1", "engine": version, "platform": "linux/amd64",
              "kit_sha256": engine.KIT_SHA256, "compiler_sha256": sha(kit), "interpreter": checks.GNU,
              "routes": projects.ROUTES, "inputs": hashes(inputs), "environments": records,
              "experiment": hashes({k: source("experiments/containers/" + k) for k in (
                  "compare.py", "engine.py", "checks.py", "projects.py",
                  "probe.sh", "routes.sh", "replay.sh", "link.sh", "execute.sh")})}
    pair_files = None
    if pair_root:
        pair_inputs = object_pair.collect(pair_root)
        report["inputs"].update(hashes(pair_inputs))
        report["experiment"]["object_pair.py"] = sha(source("experiments/containers/object_pair.py"))
    saved = {}
    emitted = None
    for name, base in engine.BASES.items():
        image_id = engine.inspect(base, base)
        out = engine.run(base, {"cerune": kit, **inputs}, job, name)
        startup = checks.startup(name, out)
        print(f"{name}: {startup}", flush=True)
        env = {"image": base, "image_id": image_id, "os": out["os"].decode().strip(),
               "release": out.get("release", b"").decode().strip(), "ldd": out["ldd"].decode().strip(),
               "libraries": {line.split()[1]: line.split()[0] for line in out["libs"].decode().splitlines()},
               "startup": startup, "exit": int(out["status"])}
        records[name] = env
        if name == "alpine":
            continue
        saved[name] = {f"{case}.{kind}": out[f"{case}.{kind}"]
                       for case in ("generic", "stop") for kind in ("ir", "vm")}
        result = {"programs": checks.executions(out, inputs["stop.ceru"]),
                  "hypot": checks.ffi(out, "hypot", inputs["hypot.ceru"])}
        if root:
            result["projects"], result["luve_exports_sha256"], result["paletta_array_heap"] = projects.verify(out)
        if pair_root:
            out_pair = engine.run(base, {"cerune": kit, **pair_inputs}, object_pair.GENERATE, name + " object pair")
            files, result["object_pair"] = object_pair.verify(out_pair)
            if pair_files is None:
                pair_files = files
            else:
                expect(files, pair_files, "Ubuntu vs Debian object pair")
        env["execution"] = result
        generated = checks.artifacts(out)
        env["emitted"] = hashes(generated)
        if emitted is None:
            emitted = generated
        else:
            for key in checks.ARTIFACTS:
                expect(generated[key], emitted[key], "Ubuntu vs Debian " + key)
            expect(result, records["ubuntu"]["execution"], "Ubuntu vs Debian execution")
    # The replay jobs receive only the compiler and the four saved programs.
    expect(saved["ubuntu"], saved["debian"], "Ubuntu vs Debian saved IR and VM")
    for writer, reader in (("ubuntu", "debian"), ("debian", "ubuntu")):
        images = saved[writer]
        out = engine.run(engine.BASES[reader], {"cerune": kit, **images}, script("replay.sh"),
                         f"{writer} to {reader} replay")
        records[reader]["replay"] = {"built_on": writer, "results": checks.replay(images, out, inputs)}
        print(f"{writer} -> {reader}: replay matched four saved programs")
    if builders is not None:
        probe = {p: source(p) for p in PROBE_C}
        report["inputs"].update(hashes({**probe, **bindings()}))
        ubuntu = None
        for name, base in engine.BASES.items():
            image = engine.inspect(builders[name], base)
            record, ubuntu = linked(name, image, emitted, kit, probe, ubuntu)
            if name == "debian":
                expect(record["ffi"], records["ubuntu"]["linked"]["ffi"], "linked FFI")
            if pair_files:
                record["object_pair"] = object_pair.link_and_run(name, image, pair_files)
                print(f"{name}: object pair returned 37 in both orders via cc and Symnexa")
            records[name]["linked"] = record
            print(f"{name}: C, ASM, Object matched. Ubuntu ELF exit {record['ubuntu_executable']['exit']}")
    return report


def toolchains(path):
    refs = json.loads(path.read_text(encoding="utf-8"))
    if (not isinstance(refs, dict) or set(refs) != set(engine.BASES)
            or not all(isinstance(value, str) for value in refs.values())):
        raise ValueError("Expected three local image IDs from prepare")
    return refs


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    actions = parser.add_subparsers(dest="action", required=True)
    actions.add_parser("images", help="print the three required base image references")
    prep = actions.add_parser("prepare", help="build optional link tools using package repositories")
    prep.add_argument("output", type=Path)
    run = actions.add_parser("run", help="compare in offline containers")
    run.add_argument("archive", type=Path)
    run.add_argument("output", type=Path)
    run.add_argument("--projects", type=Path, help="parent of reviewed sibling checkouts")
    run.add_argument("--toolchains", type=Path, help="local IDs from prepare")
    run.add_argument("--object-pair", type=Path, help="parent of Sashimi and Symnexa checkouts (requires --toolchains)")
    args = parser.parse_args()
    if args.action == "run" and args.object_pair and not args.toolchains:
        parser.error("--object-pair requires --toolchains")
    if args.action == "images":
        print(*engine.BASES.values(), sep="\n")
        return
    if args.output.exists() or not args.output.parent.is_dir():
        raise ValueError("Choose a new file in an existing output directory")
    version = engine.engine()
    if args.action == "prepare":
        result = engine.prepare()
    else:
        builders = toolchains(args.toolchains) if args.toolchains else None
        result = compare(args.archive, args.projects, builders, version, args.object_pair)
    with args.output.open("x", encoding="utf-8", newline="\n") as stream:
        stream.write(json.dumps(result, indent=2, sort_keys=True) + "\n")


if __name__ == "__main__":
    try:
        main()
    except (OSError, subprocess.TimeoutExpired, tarfile.TarError, KeyError, TypeError, IndexError,
            struct.error, UnicodeError, json.JSONDecodeError) as exc:
        sys.exit("Comparison incomplete: " + type(exc).__name__)
    except ValueError as exc:
        sys.exit(str(exc))
