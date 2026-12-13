"""First-frame measurements on Linux. Run at the repository root with GNU time."""
import argparse
import hashlib
from pathlib import Path
import statistics
import subprocess
import tempfile
import time

ROUTES = (("run",), ("run-mir",), ("run-mir", "--ssa"), ("run-vm",))
SUBMIT = "if !batch::submit(borrow row) { return; }"
DIRECT = (
    "for (mut k: i64 = 0; k < 140; k = k+1) { item: batch::Shape = row[k]; "
    'print([item.op,item.a,item.b,item.c,item.d,item.e,item.f,item.color,0]); print(""); }'
)


def frame(command, work):
    # Keep the parent's memory out of the compiler's high-water mark.
    rss = work / "rss"
    with tempfile.TemporaryFile(dir=work) as out:
        start = time.perf_counter_ns()
        subprocess.run(
            ["/usr/bin/time", "-f", "%M", "-o", rss, *command],
            cwd=work, input=b"Q\n", stdout=out, check=True, timeout=90,
        )
        elapsed = (time.perf_counter_ns() - start) / 1_000_000
        out.seek(0)
        return out.read(), elapsed, int(rss.read_text())


def measure(work, compiler, previous):
    source = Path("examples/gallery/waves.ceru").read_text(encoding="utf-8")
    if source.count(SUBMIT) != 1:
        raise ValueError("expected one submission per row in Waves")
    (work / "batch.ceru").write_text(source, encoding="utf-8")
    (work / "single.ceru").write_text(source.replace(SUBMIT, DIRECT), encoding="utf-8")
    reference = None
    print("route,case,median_ms,peak_rss_KiB")
    for route, *flags in ROUTES:
        cases = [("individual", compiler, "single.ceru"), ("batch", compiler, "batch.ceru")]
        if previous:
            cases.insert(1, ("previous-batch", previous, "batch.ceru"))
        samples = {label: [] for label, _, _ in cases}
        for iteration in range(4):
            # Rotate the first case to reduce the effect of run order.
            for label, binary, filename in cases:
                data, ms, kib = frame([binary, route, filename, *flags], work)
                if reference is None:
                    reference = data
                    if not data.startswith(b"[100,") or data.count(b"[100,") != 1:
                        raise ValueError("expected one Waves frame")
                if data != reference:
                    raise ValueError(f"frame differs on {route} {flags} {label}")
                if iteration:
                    samples[label].append((ms, kib))
            cases.append(cases.pop(0))
        for label, values in samples.items():
            ms = statistics.median(t for t, _ in values)
            rss = max(k for _, k in values)
            print(f"{' '.join([route, *flags])},{label},{ms:.2f},{rss}", flush=True)
    print(f"{len(reference)} bytes, SHA-256 {hashlib.sha256(reference).hexdigest()}")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("compiler", type=Path)
    parser.add_argument("--previous", type=Path)
    args = parser.parse_args()
    with tempfile.TemporaryDirectory() as directory:
        measure(Path(directory), args.compiler.resolve(),
                args.previous.resolve() if args.previous else None)
