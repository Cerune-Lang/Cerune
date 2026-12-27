"""Public sibling-project inputs and expected results for the container comparison."""

import os
import tomllib
from pathlib import Path

from engine import sha


MANIFEST = ("Cerune.toml", "Cerune.test.toml")
# Cerune validates every registered target before choosing the requested test.
PALETTA = (
    "Cerune.toml", "src/paletta.ceru", "src/configure.ceru",
    "lib/json.ceru", "lib/evidence.ceru", "lib/plan.ceru", "lib/verify.ceru",
    "lib/exports.ceru", "tests/exports.ceru", "tests/export_cases.ceru",
    "tests/json.ceru", "tests/evidence.ceru", "tests/verify.ceru", "tests/rejections.ceru",
    "examples/sum.ceru", "examples/stop.ceru", "examples/array.ceru", "examples/matrix.ceru",
)
FILES = {
    "Cordette/packages/discord": MANIFEST + (
        "src/permissions.ceru", "src/messages.ceru", "tests/permissions.ceru", "tests/messages.ceru",
    ),
    "Paletta": PALETTA + ("Cerune.test.toml", "examples/array_space.ceru"),
    "Luve": MANIFEST + (
        "Cerune.lock", "src/guides.ceru", "src/session.ceru", "src/luve.ceru",
        "src/luve-evidence.ceru", "src/luve-check.ceru", "tests/session.ceru",
        "tests/replies.ceru", "tests/search.ceru", "src/luve-exports.ceru",
        "Cerune.permissions.toml", "tests/exports.jsonl", "tests/exports/native.json", "tests/exports/wat.json",
    ),
    "Luve/vendor/Paletta": PALETTA,
    "Cisa": MANIFEST + ("src/cpu.ceru",),
    "Nerune": ("examples/paletta/program.ceru",),
}

MAX_BYTES = 64 * 1024
LUVE_LOCK = b"0ee8ad8ed5e9417ab4dee177a978cc2407a19fc422f3b05c82ef5784ecd0eed8  Cerune.lock\n"


def read_input(root, name):
    path = root / name
    if not path.is_relative_to(root) or path.resolve(strict=True) != path or not path.is_file():
        raise ValueError("Expected a regular input file without links")
    with path.open("rb") as stream:
        data = stream.read(MAX_BYTES + 1)
    if len(data) > MAX_BYTES:
        raise ValueError("Input exceeds 64 KiB")
    return data


def collect(root: Path) -> dict[str, bytes]:
    """Keep the original line endings. A changed lock must fail the compiler's check."""
    root = Path(os.path.abspath(root))
    inputs = {}
    try:
        for project, names in FILES.items():
            for name in names:
                relative = f"{project}/{name}"
                inputs[f"apps/{relative}"] = read_input(root, relative)
    except (OSError, RuntimeError):
        raise ValueError("Cannot read the public project fixtures or Luve's Paletta submodule") from None
    return inputs


SCRIPT = """\
project_test() {
    folder="apps/$1"
    shift
    ./cerune project test --manifest "$folder/Cerune.toml" --tests "$folder/Cerune.test.toml" --allow-read "$folder" "$@"
}
project_test Cordette/packages/discord > out/project-cordette.txt
project_test Paletta --case json > out/project-paletta-json.txt
project_test Paletta --case evidence > out/project-paletta-evidence.txt
project_test Paletta --case exports > out/project-paletta-exports.txt
project_test Paletta --case export-cases > out/project-paletta-export-cases.txt
./cerune project lock --manifest apps/Luve/Cerune.toml --allow-read apps/Luve --check > out/project-luve-lock.txt
project_test Luve --case search > out/project-luve-search.txt
project_test Luve --case tool-input > out/project-luve-tool-input.txt
project_test Luve --case malformed > out/project-luve-malformed.txt
for route in hir mir ssa vm; do
    ./cerune project run luve-exports --manifest apps/Luve/Cerune.toml --allow-read apps/Luve \\
        --permissions-sha256 c197cc0878694bc16d6260d5376365e0c0826856e2a3c92b3d75bad0c75f83c0 \\
        --route "$route" --file-root apps/Luve/tests/exports \\
        < apps/Luve/tests/exports.jsonl > "out/project-luve-exports-$route.txt"
done
project_test Cisa --case nested-calls > out/project-cisa.txt
program=apps/Nerune/examples/paletta/program.ceru
./cerune run "$program" > out/project-nerune-hir.txt
./cerune run-mir "$program" > out/project-nerune-mir.txt
./cerune run-mir "$program" --ssa > out/project-nerune-ssa.txt
./cerune run-vm "$program" > out/project-nerune-vm.txt
"""

ROUTES = ("hir", "mir", "ssa", "vm")


# A fixed array of single-byte numbers isolates array storage from input-line buffers.
ARRAY_ELEMENTS = 4096
ARRAY_INPUT = b"[" + b"7," * (ARRAY_ELEMENTS - 1) + b"7]"
# Successful array allowance in bytes and the stop one byte below it (Cerune 0.12.0).
ARRAY_LIMITS = {
    "keep": (196592, "node=12717 file=2 bytes=12173..12179"),
    "walk": (8, "node=29829 file=3 bytes=4186..4215"),
    "exports": (2032, "node=40180 file=4 bytes=4186..4215"),
}


def array_inputs(manifest: bytes) -> dict[str, bytes]:
    # Reuse the two JSON lines from the registered Paletta test.
    try:
        stdin = tomllib.loads(manifest.decode())["tests"]["exports"]["stdin"]
    except (KeyError, TypeError, ValueError):
        raise ValueError("Cannot read Paletta exports test input") from None
    if not isinstance(stdin, str) or len(stdin.splitlines()) != 2:
        raise ValueError("Expected two lines for the Paletta exports test")
    files = {"array.json": ARRAY_INPUT, "exports.stdin": stdin.encode()}
    for mode, (limit, _) in ARRAY_LIMITS.items():
        files[f"array-{mode}.limit"] = str(limit).encode()
    return files


def verify_arrays(outputs: dict[str, bytes]) -> dict:
    results = {}
    for mode, (limit, origin) in ARRAY_LIMITS.items():
        failure = f"cerune: runtime-v1 code=allocation-limit-exceeded {origin}"
        expected = b"match\n2\n" if mode == "exports" else f"{ARRAY_ELEMENTS}\n".encode()
        for route in ROUTES:
            name = f"project-array-{mode}-{route}"
            if (outputs.get(name + ".ok") != expected
                    or outputs.get(name + ".exit") != b"1\n"
                    or outputs.get(name + ".prior") != b""
                    or outputs.get(name + ".error") != (failure + "\n").encode()):
                raise ValueError(f"Missing or unexpected Paletta array result for {mode} on {route}")
        results[mode] = {"success_bytes": limit, "stop_bytes": limit - 1, "diagnostic": failure}
    return {"elements": ARRAY_ELEMENTS, "limits": results}


# Include initialization, the matched declaration, redacted searches and both refusals.
LUVE_REPLIES_SHA256 = "6df26a40a1b714ee60420a4f0db4fdbc558028885946276f06d928c6db985b81"


def verify_replies(outputs: dict[str, bytes]) -> dict[str, str]:
    """Check all eight JSON-RPC replies in order without copying them into the report."""
    digests = {}
    for route in ROUTES:
        data = outputs.get(f"project-luve-exports-{route}.txt")
        digest = sha(data) if data is not None else None
        if digest != LUVE_REPLIES_SHA256:
            raise ValueError(f"Missing or unexpected Luve exports replies for {route}")
        digests[route] = digest
    return digests


def _passes(case: str, entry: str) -> bytes:
    return "".join(f"PASS\t{case}\t{entry}\t{route}\n" for route in ROUTES).encode()


def verify(outputs: dict[str, bytes]) -> tuple[dict[str, int], dict[str, str], dict]:
    """Compare entire reports, including route order and the registered test totals."""
    def check(label: str, expected: bytes) -> None:
        if outputs.get(f"project-{label}.txt") != expected:
            raise ValueError(f"Missing or unexpected project result for {label}")

    check("luve-lock", LUVE_LOCK)
    check("cordette", _passes("access", "tests/permissions.ceru") + _passes("mentions", "tests/messages.ceru"))
    counts = {"cordette": 8}
    for label, case, entry, total in (
        ("paletta-json", "json", "tests/json.ceru", 44),
        ("paletta-evidence", "evidence", "tests/evidence.ceru", 44),
        ("paletta-exports", "exports", "tests/exports.ceru", 44),
        ("paletta-export-cases", "export-cases", "tests/export_cases.ceru", 44),
        ("luve-search", "search", "tests/search.ceru", 20),
        ("luve-tool-input", "tool-input", "tests/session.ceru", 20),
        ("luve-malformed", "malformed", "tests/session.ceru", 20),
        ("cisa", "nested-calls", "src/cpu.ceru", 4),
    ):
        expected = b"Selected project tests\n" + _passes(case, entry)
        check(label, expected + f"4 of {total} registered runs selected\n".encode())
        project = label.split("-")[0]
        counts[project] = counts.get(project, 0) + len(ROUTES)

    for route in ROUTES:
        check(f"nerune-{route}", b"NERUNE_PALETTA_DIFF_VERIFY:\n" + b"true\n" * 7)
    counts["nerune"] = len(ROUTES)
    replies = verify_replies(outputs)
    counts["luve"] += len(replies)
    arrays = verify_arrays(outputs)
    counts["paletta"] += 2 * len(ARRAY_LIMITS) * len(ROUTES)
    return counts, replies, arrays
