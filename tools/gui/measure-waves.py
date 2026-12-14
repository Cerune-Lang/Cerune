"""Run at the repository root. Whole-frame timings require GNU time on Linux."""
import argparse
import hashlib
import json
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


# Use the real batch code. A changed statement must fail here instead of
# silently moving a timing point. Only the temporary module reads the clock.
def prepare_stages(work):
    source = Path("examples/gallery/waves.ceru").read_text(encoding="utf-8")
    batch = Path("src/standard/draw_batch.ceru").read_text(encoding="utf-8")
    if source.count('"std:draw::batch"') != 1 or source.count(SUBMIT) != 1:
        raise ValueError("expected a single batch import and submission in Waves")
    start = "    mut buffer: [u8]"
    end = "    print(text::from_utf8(array_copy_range(buffer,0,k-1)));"
    if batch.count(start) != 1 or batch.count(end) != 1:
        raise ValueError("update the measurement points in draw_batch.ceru")
    batch = 'import "std:time" as clock;\n' + batch.replace(
        start, "    begin: = clock::monotonic_ns();\n" + start
    ).replace(end, """    formatted: = clock::monotonic_ns();
    data: = array_copy_range(buffer,0,k-1);
    sliced: = clock::monotonic_ns();
    line: = text::from_utf8(data);
    decoded: = clock::monotonic_ns();
    print(line);
    written: = clock::monotonic_ns();

    // Independent loop over the same bytes. Its time cannot be subtracted
    // from formatting, which has a different mix of indices and arithmetic.
    mut copy: [u8] = array_repeat::<u8>(0u8, k-1);
    ready: = clock::monotonic_ns();
    for (mut j: i64 = 0; j < k-1; j = j+1) { copy[j] = data[j]; }
    copied: = clock::monotonic_ns();
    if text::from_utf8(copy) != line { return false; }
    print("waves-ns");
    print([formatted-begin,sliced-formatted,decoded-sliced,written-decoded,copied-ready]);""")
    (work / "batch.ceru").write_text(batch, encoding="utf-8")
    (work / "stages.ceru").write_text(
        source.replace('"std:draw::batch"', '"batch.ceru"'), encoding="utf-8"
    )


def stage_totals(output, reference):
    # Every sample belongs to a row. Only the extra timing lines are removed.
    totals = [0] * 5
    pieces = output.split(b"waves-ns\n")
    if len(pieces) != 17:
        raise ValueError("expected timing records for all 16 rows")
    frame_bytes = bytearray(pieces[0])
    for piece in pieces[1:]:
        record, _, rest = piece.partition(b"\n")
        times = json.loads(record)
        if (not isinstance(times, list) or len(times) != len(totals)
                or any(type(value) is not int or value < 0 for value in times)):
            raise ValueError(f"invalid row timing {record!r}")
        totals = [a + b for a, b in zip(totals, times)]
        frame_bytes.extend(rest)
    if frame_bytes != reference:
        raise ValueError("timing changed the drawing commands")
    return totals


def measure_stages(work, compiler, previous):
    prepare_stages(work)
    reference = subprocess.run(
        [compiler, "run-vm", "examples/gallery/waves.ceru"],
        input=b"Q\n", stdout=subprocess.PIPE, check=True, timeout=90,
    ).stdout
    digest = hashlib.sha256(reference).hexdigest()
    if digest != "d82a3e5aab7bad5cc08f490dde1581a8be59ceb61faf833c846634ceee6cf11b":
        raise ValueError(f"review the changed Waves frame ({digest})")

    def collect(binary, route, *args):
        command, *flags = route
        result = subprocess.run(
            [binary, command, "stages.ceru", *flags, *args],
            cwd=work, input=b"Q\n", stdout=subprocess.PIPE, check=True, timeout=90,
        )
        return stage_totals(result.stdout, reference)

    # Seven reads per row. Squared readings give each interval a distinct
    # duration, so replay checks the placement and order of timing records.
    fixed = ",".join(str(i * i) for i in range(7 * 16))
    expected = [sum(2 * (7 * r + i) + 1 for r in range(16)) for i in (0, 1, 2, 3, 5)]
    print("route,case,format_and_store_ms,slice_ms,utf8_ms,print_ms,copy_loop_ms")
    for route in ROUTES:
        cases = [("current", compiler)]
        if previous:
            cases.insert(0, ("previous", previous))
        samples = {label: [] for label, _ in cases}
        for label, binary in cases:
            if collect(binary, route, "--clock-samples-ns", fixed) != expected:
                raise ValueError(f"clock replay differs on {route} {label}")
        # Use the same three warmups and ten runs as Whitebase.
        for iteration in range(13):
            for label, binary in cases:
                times = collect(binary, route)
                if iteration >= 3:
                    samples[label].append(times)
            cases.reverse()
        for label, values in samples.items():
            medians = [f"{statistics.median(c) / 1e6:.3f}" for c in zip(*values)]
            print(" ".join(route), label, *medians, sep=",", flush=True)
    print(f"{len(reference)} bytes, SHA-256 {digest}")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("compiler", type=Path)
    parser.add_argument("--previous", type=Path)
    parser.add_argument("--stages", action="store_true", help="time batch stages using std:time")
    args = parser.parse_args()
    with tempfile.TemporaryDirectory() as directory:
        run = measure_stages if args.stages else measure
        run(Path(directory), args.compiler.resolve(),
            args.previous.resolve() if args.previous else None)
