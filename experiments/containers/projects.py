"""Public sibling-project inputs and expected results for the container comparison."""

import os
from pathlib import Path


MANIFEST = ("Cerune.toml", "Cerune.test.toml")
# Cerune validates every registered target before choosing the requested test.
PALETTA = (
    "Cerune.toml", "src/paletta.ceru", "src/configure.ceru",
    "lib/json.ceru", "lib/evidence.ceru", "lib/plan.ceru", "lib/verify.ceru",
    "tests/json.ceru", "tests/evidence.ceru", "tests/verify.ceru", "tests/rejections.ceru",
    "examples/sum.ceru", "examples/stop.ceru", "examples/array.ceru", "examples/matrix.ceru",
)
FILES = {
    "Cordette/packages/discord": MANIFEST + (
        "src/permissions.ceru", "src/messages.ceru", "tests/permissions.ceru", "tests/messages.ceru",
    ),
    "Paletta": PALETTA + ("Cerune.test.toml",),
    "Luve": MANIFEST + (
        "Cerune.lock", "src/guides.ceru", "src/session.ceru", "src/luve.ceru",
        "src/luve-evidence.ceru", "src/luve-check.ceru", "tests/session.ceru",
        "tests/replies.ceru", "tests/search.ceru",
    ),
    "Luve/vendor/Paletta": PALETTA,
    "Cisa": MANIFEST + ("src/cpu.ceru",),
    "Nerune": ("examples/paletta/program.ceru",),
}

MAX_BYTES = 64 * 1024
LUVE_LOCK = b"363f04f68c09c7851b974ae0b6c951726a32cde5c693ab4bc706efc7539a6473  Cerune.lock\n"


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
./cerune project lock --manifest apps/Luve/Cerune.toml --allow-read apps/Luve --check > out/project-luve-lock.txt
project_test Luve --case tool-input > out/project-luve-tool-input.txt
project_test Luve --case malformed > out/project-luve-malformed.txt
project_test Cisa --case nested-calls > out/project-cisa.txt
program=apps/Nerune/examples/paletta/program.ceru
./cerune run "$program" > out/project-nerune-hir.txt
./cerune run-mir "$program" > out/project-nerune-mir.txt
./cerune run-mir "$program" --ssa > out/project-nerune-ssa.txt
./cerune run-vm "$program" > out/project-nerune-vm.txt
"""

ROUTES = ("hir", "mir", "ssa", "vm")


def _passes(case: str, entry: str) -> bytes:
    return "".join(f"PASS\t{case}\t{entry}\t{route}\n" for route in ROUTES).encode()


def verify(outputs: dict[str, bytes]) -> dict[str, int]:
    """Compare entire reports, including route order and the registered test totals."""
    def check(label: str, expected: bytes) -> None:
        if outputs.get(f"project-{label}.txt") != expected:
            raise ValueError(f"Missing or unexpected project result for {label}")

    check("luve-lock", LUVE_LOCK)
    check("cordette", _passes("access", "tests/permissions.ceru") + _passes("mentions", "tests/messages.ceru"))
    counts = {"cordette": 8}
    for label, case, entry, total in (
        ("paletta-json", "json", "tests/json.ceru", 36),
        ("paletta-evidence", "evidence", "tests/evidence.ceru", 36),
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
    return counts
