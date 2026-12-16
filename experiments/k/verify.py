"""Check choose against Lean, concrete K runs and optional K reachability claims."""
import argparse
import json
import os
import subprocess
import tempfile
from pathlib import Path
from string import Template

ROOT = Path(__file__).resolve().parents[2]
MODEL = ROOT / "experiments/k/choose.k"
FIXTURE = ROOT / "experiments/lean/branch.ceru"
ROUTES = {"hir": ["run"], "mir": ["run-mir"], "ssa": ["run-mir", "--ssa"], "vm": ["run-vm"]}
for optimization in ("ssa-const-fold-v1", "ssa-copy-elim-v1", "ssa-sccp-v1", "ssa-licm-v1"):
    ROUTES[optimization] = ["run-mir", "--ssa", "--pass", optimization]


def execute(args, cwd=ROOT, expected=0):
    p = subprocess.run(args, cwd=cwd, capture_output=True, text=True, encoding="utf8")
    if p.returncode != expected:
        raise RuntimeError(f"{args}: exit {p.returncode}, expected {expected}\n{p.stdout}\n{p.stderr}")
    return p


def k_execution(directory, program, definition):
    directory.mkdir()
    model = directory / "choose.k"
    model.write_text(definition, encoding="utf8")
    execute(["kompile", "choose.k", "--backend", "llvm"], cwd=directory)
    raw = execute(["krun", program, "--definition", "choose-kompiled", "--output", "json"], cwd=directory).stdout
    (directory / "result.json").write_text(raw, encoding="utf8")
    return read_events(raw)


def read_events(raw):
    result = json.loads(raw)
    assert (result["format"], result["version"]) == ("KAST", 4)
    state, = [x for x in result["term"]["args"] if x["label"]["name"] == "<state>"]
    cells = {cell["label"]["name"]: cell["args"][0] for cell in state["args"]}
    assert cells["<input>"]["token"] == "256" and cells["<k>"]["items"] == []
    pending = [cells["<events>"]]
    observations = [[] for _ in range(256)]
    while pending:
        term = pending.pop()
        args = term.get("args", [])
        label = term["label"]["name"]
        if label == "enteredRight":
            i = int(args[0]["token"])
            assert 0 <= i < 256
            observations[i].append(("right",))
        elif label in ("returned", "decided", "integerOverflow"):
            i = int(args[0]["token"])
            assert 0 <= i < 256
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
        else:
            assert label in ("_List_", ".List", "ListItem"), label
            pending.extend(reversed(args))
    return observations


def lean_table(directory):
    execute(["cargo", "run", "--locked", "--quiet", "--example", "lean_verification"])
    generated = ROOT / "target/lean-verification/BranchVerified.lean"
    source = directory / "Table.lean"
    source.write_text(generated.read_text(encoding="utf8") + """
#eval do
  for i in List.range 256 do
    IO.println s!"row {i} {CeruneProof.render (CeruneProof.branchExpected i)}"
""", encoding="utf8")
    output = execute([os.environ.get("CERUNE_TEST_LEAN", "lean"), source]).stdout
    (directory / "lean.txt").write_text(output, encoding="utf8")
    rows = [line for line in output.splitlines() if line.startswith("row ")]
    assert len(rows) == 256
    return rows


def route_observations(directory, command, name):
    binary = ROOT / "target/debug" / ("cerune.exe" if os.name == "nt" else "cerune")
    observations = [[] for _ in range(256)]
    for inputs in (range(254), [254], [255]):
        # Functions precede the fixture's top-level print calls. Preserve the definition bytes.
        src = directory / f"inputs-{inputs[0]}.ceru"
        prefix = FIXTURE.read_bytes()
        calls = "".join(f"print(choose({i}));\n" for i in inputs)
        src.write_bytes(prefix + b"\n" + calls.encode())
        trace = directory / f"{name}-{inputs[0]}.jsonl"
        command_name, *options = command
        args = [binary, command_name, src, *options, "--diagnostic-format", "runtime-v1"]
        expected = int(inputs[0] >= 254)
        plain = execute(args, expected=expected)
        p = execute([*args, "--trace", trace], expected=expected)
        assert (plain.stdout, plain.stderr) == (p.stdout, p.stderr), (name, inputs[0])
        events = [json.loads(line) for line in trace.read_text(encoding="utf8").splitlines()]
        assert events.pop() == {"schema": "trace-v1", "event": "end", "status": "complete"}
        outputs = iter(map(int, p.stdout.splitlines()))
        # First run the five calls already in branch.ceru, then the inputs for this batch.
        all_inputs = [0, 126, 127, 128, 253, *inputs]
        assert len(events) == 3 * len(all_inputs)
        for n, i in enumerate(all_inputs):
            call, branch, end = events[n*3:n*3+3]
            assert (call["event"], call["function"], branch["event"]) == ("call", "choose", "branch")
            def site(row):
                return tuple(row[k] for k in ("node", "file", "start", "end"))
            if end["event"] == "return":
                assert end["function"] == "choose"
                outcome = ("return", next(outputs), site(end))
            else:
                assert end["event"] == "stop"
                outcome = ("stop", end["code"], site(end))
            if n < 5:
                assert outcome[:2] == ("return", (1, 127, 129, 130, 255)[n]), (name, outcome)
            else:
                observations[i] = [("branch", branch["taken"], site(branch)), outcome]
        assert next(outputs, None) is None
        if inputs[0] >= 254:
            assert "runtime-v1 code=integer-overflow" in p.stderr
        else:
            assert not p.stderr
    return observations


def specification(program, hir, source):
    # Get IDs from the executor, not from K. Require each span to name the
    # intended expression even if both the exporter and the executor change.
    def site(event, kind, text):
        label, _, (node, file, start, end) = event
        assert label == kind and file == 0 and source[start:end] == text, event
        return f"site({node},{file},{start},{end})"

    spec = MODEL.with_name("choose-spec.k.in").read_text(encoding="utf8")
    assert spec.split("module CHOOSE-WRONG-SPEC")[0].count("claim <k>") == 4
    return Template(spec).substitute(
        body=program.strip(),
        condition=site(hir[0][0], "branch", b"value < 128 && value + 128 < 255"),
        yes=site(hir[0][1], "return", b"return value + 1;"),
        no=site(hir[128][1], "return", b"return value + 2;"),
        overflow=site(hir[254][1], "stop", b"value + 2"),
    )


def prove(directory, rules, spec):
    directory.mkdir()
    (directory / "choose.k").write_text(rules, encoding="utf8")
    (directory / "choose-spec.k").write_text(spec, encoding="utf8")
    execute(["kompile", "choose.k", "--backend", "haskell", "--main-module", "CHOOSE-CALL",
             "--syntax-module", "CHOOSE-SYNTAX"], cwd=directory)

    def check(module, log):
        output = subprocess.run(
            ["kprove", "choose-spec.k", "--definition", "choose-kompiled", "--spec-module", module],
            cwd=directory, capture_output=True, text=True, encoding="utf8", timeout=300,
        )
        (directory / log).write_text(output.stdout + output.stderr, encoding="utf8")
        return output

    proof = check("CHOOSE-SPEC", "kprove.txt")
    if proof.returncode or proof.stdout.strip() != "#Top":
        raise RuntimeError(f"kprove exited {proof.returncode}\n{proof.stdout}\n{proof.stderr}")
    print("kprove: #Top for four choose claims covering 0..255", flush=True)

    # A prover crash or a parse error is not evidence against the wrong claim.
    wrong = check("CHOOSE-WRONG-SPEC", "counterexample.txt")
    state = "".join(wrong.stdout.split())
    if (wrong.returncode != 1 or "<input>128</input>" not in state
            or "decided(128,false," not in state or "returned(128,130," not in state):
        raise RuntimeError(f"Missing counterexample for 128\n{wrong.stdout}\n{wrong.stderr}")
    print("kprove rejected 131 for input 128 and reported the actual value 130.", flush=True)


def check_outcomes(events, lean):
    # Only K records right-operand entry. Check its exact position and count
    # before comparing the remaining events with Cerune's trace-v1.
    observed = []
    for i, row in enumerate(events):
        prefix = [("right",)] if i < 128 else []
        assert row[:len(prefix)] == prefix, (i, row)
        row = row[len(prefix):]
        assert len(row) == 2 and row[0][0] == "branch", (i, row)
        kind, value, (node, file, start, end) = row[1]
        render = f"ok {value}" if kind == "return" else f"{value} node={node} source={file} bytes={start}..{end}"
        assert lean[i] == f"row {i} {render}", (lean[i], row)
        observed.append(row)
    return observed


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--prove", action="store_true", help="Check the four single-call claims with kprove")
    args = parser.parse_args()
    if not __debug__:
        parser.error("verification needs Python assertions enabled")
    (ROOT / "target").mkdir(exist_ok=True)
    directory = Path(tempfile.mkdtemp(prefix="k-choose-", dir=ROOT / "target"))
    print(f"Artifacts: {directory}", flush=True)
    program = directory / "choose.term"
    program.write_text(execute(["cargo", "run", "--locked", "--quiet", "--example", "k_choose"]).stdout, encoding="utf8")
    execute(["cargo", "build", "--locked", "--quiet", "--bin", "cerune"])
    lean = lean_table(directory)
    rules = MODEL.read_text(encoding="utf8")
    observed = check_outcomes(k_execution(directory / "reference", program, rules), lean)
    hir = route_observations(directory, ROUTES["hir"], "hir")
    for name, command in ROUTES.items():
        actual = hir if name == "hir" else route_observations(directory, command, name)
        for i, (left, right) in enumerate(zip(observed, actual, strict=True)):
            assert left == right, (name, i, left, right)
    print("K, Lean, four executors and four SSA passes agree on 256 outcomes; all branch, return and stop sites match the executors.", flush=True)
    before = "andThen(truth(false), _) => truth(false)"
    assert rules.count(before) == 1
    eager = rules.replace(before, "andThen(truth(false), R) => andThen(truth(true), R)")
    mutant = k_execution(directory / "eager", program, eager)
    for i in (128, 254):
        entered, stop = mutant[i]
        assert entered == ("right",) and stop[:2] == ("stop", "integer-overflow")
        _, _, start, end = stop[2]
        assert FIXTURE.read_bytes()[start:end] == b"value + 128"
    assert observed[128][1][:2] == ("return", 130)
    assert observed[254][1][:2] == ("stop", "integer-overflow")
    print("Eager evaluation changes input 128's result and 254's stop site.", flush=True)
    if args.prove:
        spec = specification(program.read_text(encoding="utf8"), hir, FIXTURE.read_bytes())
        prove(directory / "proof", rules, spec)


if __name__ == "__main__":
    main()
