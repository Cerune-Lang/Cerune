"""Measure the executables from registers.ceru. Pass a trusted output directory and Clang."""
import argparse
from pathlib import Path
import statistics
import subprocess
import sys
import tempfile
import time

EXPECTED = b"2500000\n1250000\n50000005000000\n"


def run(command):
    process = subprocess.run(
        command, capture_output=True, timeout=30,
        creationflags=getattr(subprocess, "CREATE_NO_WINDOW", 0),
    )
    if process.returncode or process.stderr:
        raise RuntimeError((command, process.returncode, process.stderr))
    return process.stdout


def measure(root, clang, temp, ext):
    windows = sys.platform == "win32"
    flags = [] if windows else ["-no-pie"]
    programs = {}
    for name in ("original", "reuse"):
        output = temp / (name + ext + (".exe" if windows else ""))
        run([clang, *flags, root / f"{name}.{ext}", "-o", output])
        programs[name] = output

    times = {key: [] for key in programs}
    for round_id in range(14):
        for name in (reversed(programs) if round_id % 2 else programs):
            start = time.perf_counter_ns()
            stdout = run([programs[name]])
            elapsed = time.perf_counter_ns() - start
            if stdout != EXPECTED:
                raise RuntimeError((ext, name, stdout, EXPECTED))
            if round_id >= 2:
                times[name].append(elapsed / 1_000_000)
    for name, samples in times.items():
        print(ext, name, f"median {statistics.median(samples):.3f} ms", samples)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("directory", type=Path)
    parser.add_argument("--clang", required=True)
    args = parser.parse_args()
    with tempfile.TemporaryDirectory(dir=args.directory) as scratch:
        for suffix in ("o", "s"):
            measure(args.directory, args.clang, Path(scratch), suffix)
