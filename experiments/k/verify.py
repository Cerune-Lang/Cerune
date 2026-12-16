"""Compare K with Lean, concrete Cerune execution and four individual SSA passes."""
import argparse
import json
import os
import subprocess
import tempfile
from dataclasses import dataclass
from pathlib import Path
from string import Template

ROOT = Path(__file__).resolve().parents[2]
MODEL = ROOT / "experiments/k/choose.k"
BINARY = ROOT / "target/debug" / ("cerune.exe" if os.name == "nt" else "cerune")
ROUTES = {"hir": ["run"], "mir": ["run-mir"], "ssa": ["run-mir", "--ssa"], "vm": ["run-vm"]}
for optimization in ("ssa-const-fold-v1", "ssa-copy-elim-v1", "ssa-sccp-v1", "ssa-licm-v1"):
    ROUTES[optimization] = ["run-mir", "--ssa", "--pass", optimization]


@dataclass(frozen=True)
class Fixture:
    name: str
    function: str
    lean_file: str
    expected: str
    first_error: int
    sample_outputs: tuple[int, ...]

    def source(self):
        return (ROOT / "experiments/lean" / f"{self.name}.ceru").read_bytes()


BRANCH = Fixture("branch", "choose", "Branch", "branchExpected", 254, (1, 127, 129, 130, 255))
CONTROL = Fixture("for_control", "advance", "For", "forExpected", 251, (5, 6, 254, 255))
FAILURE = Fixture("for_update_failure", "advance", "ForFailure", "forFailureExpected", 0, ())
LOOP = Fixture("loop", "advance", "Loop", "loopExpected", 252, (4, 5, 254, 255))
WHILE = Fixture("loop_control", "advance", "LoopControl", "controlExpected", 250, (6, 7, 254, 255))
NESTED = Fixture("nested_loop_control", "advance", "NestedControl", "nestedExpected", 254, (2, 3, 254, 255))
FIXTURES = (BRANCH, CONTROL, FAILURE, LOOP, WHILE, NESTED)


def execute(args, cwd=ROOT, expected=0):
    p = subprocess.run(args, cwd=cwd, capture_output=True, text=True, encoding="utf8", timeout=300)
    if p.returncode != expected:
        raise RuntimeError(f"{args}: exit {p.returncode}, expected {expected}\n{p.stdout}\n{p.stderr}")
    return p


def lean_table(directory, case):
    generated = ROOT / "target/lean-verification" / f"{case.lean_file}Verified.lean"
    source = directory / "Table.lean"
    source.write_text(generated.read_text(encoding="utf8") + f"""
#eval do
  for i in List.range 256 do
    IO.println s!"row {{i}} {{CeruneProof.render (CeruneProof.{case.expected} i)}}"
""", encoding="utf8")
    output = execute([os.environ.get("CERUNE_TEST_LEAN", "lean"), source]).stdout
    (directory / "lean.txt").write_text(output, encoding="utf8")
    assert sum(line.startswith("row ") for line in output.splitlines()) == 256


def drivers(directory, case, batch_size=256):
    prefix = case.source()
    if case == FAILURE:
        # The sample stops on its first call. Keep definition bytes and print a marker
        # before the selected call so each failure must preserve preceding output.
        prefix, found, rest = prefix.partition(b"print(advance(1));")
        assert found and not rest.strip()
        prefix += b"print(17);\n"
    batches = [list(range(i, min(i + batch_size, case.first_error)))
               for i in range(0, case.first_error, batch_size)]
    batches.extend([i] for i in range(case.first_error, 256))
    for inputs in batches:
        src = directory / f"inputs-{inputs[0]}.ceru"
        calls = "".join(f"print({case.function}({i}));\n" for i in inputs)
        src.write_bytes(prefix + b"\n" + calls.encode())
        yield src, inputs


def saved_drivers(directory, case):
    # Four extra calls fit beside the longest sample within the 64-node limit.
    images = {"ir": [], "vm": []}
    directory.mkdir()
    for src, inputs in drivers(directory, case, batch_size=4):
        for route, files in images.items():
            path = src.with_suffix(f".{route}.json")
            execute([BINARY, "build", route, src, "--include-sources", "-o", path])
            files.append((path, inputs))
        src.unlink()
    return images


def read_calls(events, outputs, function):
    def site(row):
        return tuple(row[k] for k in ("node", "file", "start", "end"))

    assert events.pop() == {"schema": "trace-v1", "event": "end", "status": "complete"}
    calls = []
    current = None
    for seq, event in enumerate(events, 1):
        assert event["schema"] == "trace-v1" and event["seq"] == seq, event
        kind = event["event"]
        if kind == "call":
            assert current is None and event["function"] == function, event
            current = []
            continue
        assert current is not None, event
        if kind == "branch":
            assert isinstance(event["taken"], bool), event
            current.append(("branch", event["taken"], site(event)))
            continue
        if kind == "return":
            assert event["function"] == function, event
            current.append(("return", next(outputs), site(event)))
        else:
            assert kind == "stop" and seq == len(events), event
            current.append(("stop", event["code"], site(event)))
        calls.append(current)
        current = None
    assert current is None and next(outputs, None) is None
    return calls


def route_observations(directory, case, programs, name, command):
    observations = []
    for src, inputs in programs:
        trace = directory / f"{name}-{inputs[0]}.jsonl"
        command_name, *options = command
        args = [BINARY, *command, src] if command_name == "run-image" else [BINARY, command_name, src, *options]
        args.extend(["--diagnostic-format", "runtime-v1"])
        expected = int(inputs[0] >= case.first_error)
        plain = execute(args, expected=expected)
        p = execute([*args, "--trace", trace], expected=expected)
        assert (plain.stdout, plain.stderr) == (p.stdout, p.stderr), (name, src)
        events = [json.loads(line) for line in trace.read_text(encoding="utf8").splitlines()]
        values = list(map(int, p.stdout.splitlines()))
        assert p.stdout == "".join(f"{value}\n" for value in values), (name, src)
        outputs = iter(values)
        if case == FAILURE:
            assert next(outputs) == 17
        calls = read_calls(events, outputs, case.function)
        offset = len(case.sample_outputs)
        assert len(calls) == offset + len(inputs), (name, src)
        for row, value in zip(calls[:offset], case.sample_outputs, strict=True):
            assert row[-1][:2] == ("return", value), (name, src, row)
        if expected:
            kind, code, (node, file, start, end) = calls[-1][-1]
            assert (kind, code, file) == ("stop", "integer-overflow", 0)
            assert f"runtime-v1 code={code} node={node} bytes={start}..{end}" in p.stderr, p.stderr
        else:
            assert not p.stderr
        assert len(observations) == inputs[0]
        observations.extend(calls[offset:])
    assert len(observations) == 256
    return observations


def collect(directory):
    execute(["cargo", "build", "--locked", "--quiet", "--bin", "cerune"])
    execute(["cargo", "run", "--locked", "--quiet", "--example", "lean_verification"])
    for case in FIXTURES:
        work = directory / case.name
        work.mkdir()
        term = execute(["cargo", "run", "--locked", "--quiet", "--example", "k_choose", "--", case.name])
        (work / "program.term").write_text(term.stdout, encoding="utf8")
        lean_table(work, case)
        programs = list(drivers(work, case))
        checks = [(name, command, programs) for name, command in ROUTES.items()]
        for route, files in saved_drivers(work / "images", case).items():
            checks.append((f"saved-{route}", ["run-image", route], files))
        for name, command, inputs in checks:
            actual = route_observations(work, case, inputs, name, command)
            if name == "hir":
                hir = actual
                (work / "hir.json").write_text(json.dumps(hir), encoding="utf8")
            for i, (left, right) in enumerate(zip(hir, actual, strict=True)):
                assert left == right, (case.name, name, i, left, right)
        print(f"{case.name}: eight routes and both saved images agree on all 256 inputs with and without tracing.", flush=True)


def read_events(raw):
    result = json.loads(raw)
    assert (result["format"], result["version"]) == ("KAST", 4)
    state, = [x for x in result["term"]["args"] if x["label"]["name"] == "<state>"]
    cells = {cell["label"]["name"]: cell["args"][0] for cell in state["args"]}
    assert cells["<input>"]["token"] == "256" and cells["<k>"]["items"] == []
    pending = [cells["<events>"]]
    observations = [[] for _ in range(256)]
    previous = -1
    while pending:
        term = pending.pop()
        args = term.get("args", [])
        label = term["label"]["name"]
        if label in ("_List_", ".List", "ListItem"):
            pending.extend(reversed(args))
            continue
        i = int(args[0]["token"])
        assert 0 <= i < 256 and previous <= i <= previous + 1, (previous, i)
        previous = i
        if label in ("enteredRight", "enteredUpdate"):
            observations[i].append(("right" if label == "enteredRight" else "update",))
        else:
            assert label in ("returned", "decided", "integerOverflow"), label
            pos = args[-1]
            assert pos["label"]["name"] == "site"
            site = tuple(int(x["token"]) for x in pos["args"])
            if label == "returned":
                event = ("return", int(args[1]["token"]), site)
            elif label == "decided":
                assert args[1]["token"] in ("true", "false")
                event = ("branch", args[1]["token"] == "true", site)
            else:
                event = ("stop", "integer-overflow", site)
            observations[i].append(event)
    return observations


def checked_site(source, event, kind, text):
    # Bind a proof to actual HIR origins. Verify the bytes as well as the node.
    label, _, (node, file, start, end) = event
    assert label == kind and file == 0 and source[start:end] == text, event
    return f"site({node},{file},{start},{end})"


def specification(program, hir):
    source = BRANCH.source()
    spec = MODEL.with_name("choose-spec.k.in").read_text(encoding="utf8")
    assert spec.split("module CHOOSE-WRONG-SPEC")[0].count("claim <k>") == 4
    return Template(spec).substitute(
        body=program.strip(),
        condition=checked_site(source, hir[0][0], "branch", b"value < 128 && value + 128 < 255"),
        yes=checked_site(source, hir[0][1], "return", b"return value + 1;"),
        no=checked_site(source, hir[128][1], "return", b"return value + 2;"),
        overflow=checked_site(source, hir[254][1], "stop", b"value + 2"),
    )


def loop_specification(programs, hir):
    control, failure = CONTROL.source(), FAILURE.source()
    a, b = hir[CONTROL], hir[FAILURE]
    spec = MODEL.with_name("for-spec.k.in").read_text(encoding="utf8")
    assert spec.count("claim <k>") == 6
    return Template(spec).substitute(
        control=programs[CONTROL], failure=programs[FAILURE],
        first=checked_site(control, a[0][0], "branch", b"index < 1"),
        last=checked_site(control, a[0][2], "branch", b"2 < index"),
        returned=checked_site(control, a[0][-1], "return", b"return current + index;"),
        sum=checked_site(control, a[251][-1], "stop", b"current + index"),
        body=checked_site(control, a[254][-1], "stop", b"current + 1"),
        check=checked_site(failure, b[0][0], "branch", b"current < 255"),
        update=checked_site(failure, b[0][-1], "stop", b"index + 2"),
        failBody=checked_site(failure, b[255][-1], "stop", b"current + 1"),
    )


def while_specification(programs, hir):
    loop, control, nested = LOOP.source(), WHILE.source(), NESTED.source()
    a, b, c = hir[LOOP], hir[WHILE], hir[NESTED]
    spec = MODEL.with_name("while-spec.k.in").read_text(encoding="utf8")
    assert spec.count("claim <k>") == 9
    return Template(spec).substitute(
        loop=programs[LOOP], control=programs[WHILE], nested=programs[NESTED],
        loopReturn=checked_site(loop, a[0][-1], "return", b"return current;"),
        loopAdd=checked_site(loop, a[252][-1], "stop", b"current + 1"),
        first=checked_site(control, b[0][0], "branch", b"index < 2"),
        last=checked_site(control, b[0][2], "branch", b"3 < index"),
        returned=checked_site(control, b[0][-1], "return", b"return current + index;"),
        sum=checked_site(control, b[250][-1], "stop", b"current + index"),
        body=checked_site(control, b[254][-1], "stop", b"current + 1"),
        test=checked_site(nested, c[0][0], "branch", b"inner < 2"),
        nestedReturn=checked_site(nested, c[0][-1], "return", b"return current;"),
        nestedAdd=checked_site(nested, c[254][-1], "stop", b"current + 1"),
    )


def prove(directory, build, rules, programs, hir):
    directory.mkdir()
    build.mkdir()
    (directory / "choose.k").write_text(rules, encoding="utf8")
    (directory / "choose-spec.k").write_text(specification(programs[BRANCH], hir[BRANCH]), encoding="utf8")
    (directory / "for-spec.k").write_text(loop_specification(programs, hir), encoding="utf8")
    (directory / "while-spec.k").write_text(while_specification(programs, hir), encoding="utf8")
    (build / "choose.k").write_text(rules, encoding="utf8")
    execute(["kompile", "choose.k", "--backend", "haskell", "--main-module", "CHOOSE-CALL",
             "--syntax-module", "CHOOSE-SYNTAX"], cwd=build)

    def check(spec, module, log):
        output = subprocess.run(
            ["kprove", spec, "--definition", build / "choose-kompiled", "--spec-module", module],
            cwd=directory, capture_output=True, text=True, encoding="utf8", timeout=300,
        )
        (directory / log).write_text(output.stdout + output.stderr, encoding="utf8")
        return output

    for file, module, log in [
        ("choose-spec.k", "CHOOSE-SPEC", "kprove.txt"),
        ("for-spec.k", "FOR-SPEC", "for-kprove.txt"),
        ("while-spec.k", "WHILE-SPEC", "while-kprove.txt"),
    ]:
        proof = check(file, module, log)
        if proof.returncode or proof.stdout.strip() != "#Top":
            raise RuntimeError(f"{module} exited {proof.returncode}\n{proof.stdout}\n{proof.stderr}")
        print(f"kprove: #Top for {module}", flush=True)

    # A prover crash or a parse error is not evidence against the wrong claim.
    wrong = check("choose-spec.k", "CHOOSE-WRONG-SPEC", "counterexample.txt")
    state = "".join(wrong.stdout.split())
    if (wrong.returncode != 1 or "<input>128</input>" not in state
            or "decided(128,false," not in state or "returned(128,130," not in state):
        raise RuntimeError(f"Missing counterexample for 128\n{wrong.stdout}\n{wrong.stderr}")
    print("kprove rejected 131 for input 128 and reported the actual value 130.", flush=True)


def check_outcomes(case, events, lean, hir):
    assert len(events) == len(hir) == len(lean) == 256
    for i, row in enumerate(events):
        # K observes two extra steps. Check their exact order before comparing trace-v1.
        markers = [(j, item[0]) for j, item in enumerate(row) if item[0] in ("right", "update")]
        if case == BRANCH:
            expected = [(0, "right")] if i < 128 else []
        elif case == CONTROL:
            # At 254/255, overflow interrupts the second/first increment of current.
            count = 3 if i < 254 else 256 - i
            expected = [(j, "update") for j in (1, 4, 7)[:count]]
        elif case == FAILURE:
            expected = [(1, "update")] if i < 255 else []
        else:
            expected = []  # A while loop goes straight back to its condition.
        assert markers == expected, (case.name, i, markers, expected)
        shared = [item for item in row if item[0] not in ("right", "update")]
        visible = [[kind, value, list(site)] for kind, value, site in shared]
        assert visible == hir[i], (case.name, i, visible, hir[i])
        kind, value, (node, file, start, end) = row[-1]
        assert kind in ("return", "stop")
        render = f"ok {value}" if kind == "return" else f"{value} node={node} source={file} bytes={start}..{end}"
        assert lean[i] == f"row {i} {render}", (case.name, lean[i], row)


def compile_model(build, rules):
    build.mkdir()
    (build / "choose.k").write_text(rules, encoding="utf8")
    execute(["kompile", "choose.k", "--backend", "llvm"], cwd=build)


def run_model(build, program, output):
    # A bad update may leave the loop running forever. read_events requires completion.
    raw = execute(["krun", program, "--definition", "choose-kompiled", "--depth", "200000",
                   "--output", "json"], cwd=build).stdout
    output.write_text(raw, encoding="utf8")
    return read_events(raw)


def check_mutations(directory, build, rules, programs):
    # Alter one control transfer at a time while retaining every expression and source site.
    for case, old, new in [(CONTROL, "leaveLoop", "skipRest"), (FAILURE, "skipRest", "leaveLoop")]:
        assert programs[case].count(old) == 1
        term = directory / case.name / "mutant.term"
        term.write_text(programs[case].replace(old, new), encoding="utf8")
        result = run_model(build, term, term.with_suffix(".json"))
        if case == CONTROL:
            assert result[0].count(("update",)) == 4 and result[0][-1][:2] == ("return", 6)
            checked_site(case.source(), result[250][-1], "stop", b"current + index")
        else:
            assert result[254].count(("update",)) == 0 and result[254][-1][:2] == ("return", 254)
            checked_site(case.source(), result[255][-1], "stop", b"current + 1")
    print("Extra update after break and missing update on continue both change outcomes.", flush=True)

    # The inner loop is the final statement in the outer body. Make each transfer
    # consume both pending loop markers to simulate targeting the outer loop.
    output = directory / NESTED.name
    for op, expected, taken in [("skipRest", 0, [True, True]), ("leaveLoop", 1, [True, False])]:
        before = f"rule {op} ~> afterBody("
        assert rules.count(before) == 1
        wrong = rules.replace(before, f"rule {op} ~> afterBody(_, _, _) ~> afterBody(")
        variant = build.with_name(f"outer-{op}")
        compile_model(variant, wrong)
        result = run_model(variant, output / "program.term", output / f"outer-{op}.json")
        assert [e[:2] for e in result[0]] == [
            ("branch", taken[0]), ("branch", taken[1]), ("return", expected)
        ]
        assert result[254][-1][:2] == ("return", 254 + expected)
    print("Targeting the outer loop changes input 0 from 2 to 0 or 1 and masks overflow at 254.", flush=True)

    before = "andThen(truth(false), _) => truth(false)"
    assert rules.count(before) == 1
    eager = rules.replace(before, "andThen(truth(false), R) => andThen(truth(true), R)")
    build = build.with_name("eager")
    compile_model(build, eager)
    output = directory / BRANCH.name
    mutant = run_model(build, output / "program.term", output / "eager.json")
    for i in (128, 254):
        entered, stop = mutant[i]
        assert entered == ("right",) and stop[:2] == ("stop", "integer-overflow")
        checked_site(BRANCH.source(), stop, "stop", b"value + 128")
    print("Eager evaluation changes input 128's result and 254's stop site.", flush=True)


def check(directory, proofs):
    if not __debug__:
        raise RuntimeError("verification needs Python assertions enabled")
    rules = MODEL.read_text(encoding="utf8")
    # Keep kompile output on the Linux filesystem, including when using WSL.
    with tempfile.TemporaryDirectory(prefix="cerune-k-") as scratch:
        build = Path(scratch) / "reference"
        compile_model(build, rules)
        programs, hir = {}, {}
        for case in FIXTURES:
            work = directory / case.name
            term = work / "program.term"
            programs[case] = term.read_text(encoding="utf8").strip()
            hir[case] = json.loads((work / "hir.json").read_text(encoding="utf8"))
            lean = (work / "lean.txt").read_text(encoding="utf8").splitlines()
            events = run_model(build, term, work / "result.json")
            check_outcomes(case, events, [s for s in lean if s.startswith("row ")], hir[case])
            print(f"{case.name}: K matches Lean and all 256 HIR traces.", flush=True)
        check_mutations(directory, build, rules, programs)
        if proofs:
            prove(directory / "proof", build.with_name("proof"), rules, programs, hir)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--prove", action="store_true", help="Prove the single-call claims with kprove")
    parser.add_argument("--wsl", metavar="DISTRO", help="Run K in this WSL distribution from Windows")
    args = parser.parse_args()
    if not __debug__:
        parser.error("verification needs Python assertions enabled")
    if args.wsl is not None and (os.name != "nt" or not args.wsl.strip()):
        parser.error("--wsl requires Windows and a distribution name")
    (ROOT / "target").mkdir(exist_ok=True)
    directory = Path(tempfile.mkdtemp(prefix="k-choose-", dir=ROOT / "target"))
    print(f"Artifacts: {directory}", flush=True)
    collect(directory)
    if args.wsl:
        # Pass the directory name as an argument, never as shell or Python source.
        subprocess.run([
            "wsl.exe", "--distribution", args.wsl, "--cd", ROOT, "--exec", "python3", "-B", "-c",
            "import sys; from experiments.k.verify import ROOT, check; "
            "check(ROOT / 'target' / sys.argv[1], sys.argv[2] == '1')",
            directory.name, str(int(args.prove)),
        ], check=True)
    else:
        check(directory, args.prove)


if __name__ == "__main__":
    main()
