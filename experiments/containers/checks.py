"""Expectations for the published Linux GNU kit and these public examples."""

import json
import struct

from engine import sha
from projects import ROUTES

GNU = "/lib64/ld-linux-x86-64.so.2"
MUSL = "/lib/ld-musl-x86_64.so.1"
ARTIFACTS = ("program.c", "program.llvm", "program.qbe", "program.wat", "program.s", "program.o")
LINKED = ("from-c", "from-asm", "from-obj")
NORMAL = "MIR → Native\n0\n18446744073709551615\n7\n9\n4\n2\n18446744073709551615\n7\n9\n4\n".encode()
GENERIC = "型と長さ\n6\n9223372036854775809\n4\n日本語\n変更\n\0\r\n\n保存\ntrue\n8\n選択\n".encode()
PRIOR = "false\n除算を開始\n".encode()
FFI = {
    "hypot": b"5\n",
    "mixed": b"0\n7.75\n2\n",
    "bytes": b"Ok{}\nCerune{}\n0\n4\n[0, 255, 13, 10]\nfalse\nCallFailed{}\nC{}\n-7\n2\n[0, 255]\ntrue\n",
}


def expect(actual, expected, label):
    if actual != expected:
        raise ValueError(f"Mismatch: {label}")


def interpreter(elf):
    """Read PT_INTERP from the pinned little-endian x86-64 executable."""
    if elf[:6] != b"\x7fELF\x02\x01" or elf[18:20] != b"\x3e\x00":
        raise ValueError("Expected an x86-64 ELF executable")
    offset, = struct.unpack_from("<Q", elf, 32)
    size, count = struct.unpack_from("<HH", elf, 54)
    for i in range(count):
        kind, _, start, _, _, length = struct.unpack_from("<IIQQQQ", elf, offset + i * size)
        if kind == 3:
            return elf[start:start + length].removesuffix(b"\0").decode("ascii")
    raise ValueError("Expected PT_INTERP")


def startup(name, out):
    expect(out["arch"], b"x86_64\n", "container CPU")
    if name == "alpine":
        expect((out["status"], out["gnu"], out["version"]), (b"127\n", b"no\n", b""), "Alpine loader")
        return "missing-gnu-loader"
    expect((out["status"], out["gnu"], out["version"]), (b"0\n", b"yes\n", b"cerune 0.12.0\n"),
           f"{name} kit startup")
    return "cerune 0.12.0"


def division_error(source):
    start = source.index(b"value / divisor")
    end = start + len(b"value / divisor")
    return f"cerune: runtime-v1 code=division-by-zero node=3 bytes={start}..{end}\n".encode()


def executions(out, source):
    diagnostic = division_error(source)
    missing = b"cerune: runtime-v1 code=ffi-load-failed node=1 bytes=75..96\n"
    for route in ROUTES:
        expect(out[f"{route}.calls"], NORMAL, f"{route} native_calls")
        expect(out[f"{route}.generic"], GENERIC, f"{route} generic functions")
        expect(out[f"{route}.exit"], b"1\n", f"{route} stop exit")
        expect(out[f"{route}.error"], diagnostic, f"{route} stop location")
        expect(out[f"{route}.stop"], PRIOR, f"{route} prior output")
        expect(out[f"{route}.missing-exit"], b"1\n", f"{route} missing library exit")
        expect(out[f"{route}.missing-stdout"], b"", f"{route} missing library output")
        expect(out[f"{route}.missing-error"], missing, f"{route} missing library call site")
    return {"native_calls": {"exit": 0, "stdout_sha256": sha(NORMAL)},
            "generic": {"exit": 0, "stdout_sha256": sha(GENERIC)},
            "division": {"exit": 1, "diagnostic": diagnostic.decode().strip(), "prior_sha256": sha(PRIOR)},
            "missing_library": {"exit": 1, "diagnostic": missing.decode().strip(), "prior_sha256": sha(b"")}}


def replay(images, out, inputs):
    records = {}
    for name, (status, stdout, stderr) in {
        "generic": (0, GENERIC, b""),
        "stop": (1, PRIOR, division_error(inputs["stop.ceru"])),
    }.items():
        # The published kit chooses IR 26 / VM 21 for the generic example
        # and IR 11 / VM 6 for the function that divides by zero.
        ir, vm = (26, 21) if name == "generic" else (11, 6)
        for kind, field, version in (("ir", "format_version", ir), ("vm", "vm_format_version", vm)):
            key = f"{name}.{kind}"
            image = json.loads(images[key])
            source = name + ".ceru"
            expect(image[field], version, key + " version")
            expect(image["source_name"], source, key + " source name")
            expect(image["source_text"], inputs[source].decode(), key + " source text")
            expect(out[key + ".exit"], f"{status}\n".encode(), key + " exit")
            expect(out[key + ".stdout"], stdout, key + " stdout")
            expect(out[key + ".stderr"], stderr, key + " diagnostic")
            records[key] = {"format": version, "image_sha256": sha(images[key]), "exit": status,
                            "stdout_sha256": sha(stdout), "diagnostic": stderr.decode().strip()}
    return records


def ffi(out, case, source):
    # Compare the selected trace events, never write the complete trace to the report.
    reference = None
    for route in ROUTES:
        label = f"{route}.{case}"
        expect(out[label], FFI[case], label)
        expect(out[label + ".observed"], FFI[case], label + " with trace")
        events = [json.loads(row) for row in out[label + ".trace"].splitlines()]
        calls = [c for c in events if c["event"] in ("ffi", "ffi-bytes")]
        if reference is None:
            reference = calls
        expect(calls, reference, label + " call sites and results")
    for c in reference:
        expect(c["schema"], "trace-v1", "trace version")
        if not 0 <= c["start"] < c["end"] <= len(source):
            raise ValueError(f"Invalid FFI span: {case}")

    if case == "bytes":
        expect(len(reference), 2, "buffer call count")
        for c, binding, owner, n, code, release, status in (
            (reference[0], 3, "cerune", 4, 0, None, "ok"),
            (reference[1], 4, "c", 2, -7, 0, "ffi-call-failed"),
        ):
            expect((c["event"], c["binding"], c["owner"], c["file"], c["node"]),
                   ("ffi-bytes", binding, owner, 1, 1), "buffer site")
            expect(source[c["start"]:c["end"]], b"ffi::call_bytes(name, borrow data, 4u64)", "buffer span")
            expect((c["input"], c["capacity"], c["processed"], c["written"], c["copied"],
                    c["code"], c["release_code"], c["status"]),
                   (4, 4, n, n, n, code, release, status), "buffer transfer and release")
    else:
        expected = ([(0, 2, 1, b"hypot(3.0f64, 4.0f64)")] if case == "hypot" else
                    [(2, 0, 1, b"count_calls()"), (0, 6, 3, b"mixed(-1i8, 4u16, -2i32, 6u64, 0.25f32, 0.5f64)"),
                     (1, 0, 12, b"mark();"), (2, 0, 14, b"count_calls()")])
        expect(len(reference), len(expected), case + " call count")
        cursor = source.index(b"fn main()")
        for c, (binding, argc, node, expression) in zip(reference, expected):
            expect((c["event"], c["binding"], c["argument_count"], c["node"], c["file"], c["status"]),
                   ("ffi", binding, argc, node, 0, "ok"), case + " call")
            start = source.index(expression, cursor)
            cursor = start + len(expression)
            expect((c["start"], c["end"]), (start, cursor), case + " span")
    fields = ("event", "file", "node", "start", "end", "binding", "status", "argument_count",
              "input", "capacity", "owner", "processed", "written", "copied", "code", "release_code")
    return {"stdout_sha256": sha(FFI[case]), "calls": [{k: c[k] for k in fields if k in c} for c in reference]}


def artifacts(out):
    files = {k: out[k] for k in ARTIFACTS}
    for name, data in files.items():
        if not data.strip():
            raise ValueError(f"Empty emission: {name}")
    return files
