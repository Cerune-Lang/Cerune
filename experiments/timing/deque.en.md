# Comparing a deque with array shifts on GUI input

[日本語](deque.ja.md) · [Timing examples](README.en.md) · [Program](deque_workload.ceru) · [Nested call measurements](calls.en.md#vm-memory-for-nested-calls)

A burst of mouse movements leaves only the latest position in the queue. A cancellation needs to run first. How much time and memory does it take to shift the remaining IDs each time the program removes the first event? How much work can it save by updating successive mouse positions in place?

As part of [the work to measure each executor independently (#787)](https://github.com/Cerune-Lang/Cerune/issues/787), compare three methods on the same executor with the same input and capacity. The measurements cover a Cerune program that processes event IDs. Drawing the GUI and waiting for OS input fall outside this interval.

## How the program models GUI input

The GUI's Rust implementation of [`Input::enqueue`](../../tools/gui/native/src/input.rs#L176-L188) calls `pop_back()` to remove the last event and `push_back()` to append the latest position when both events are mouse movements. It accepts up to 254 ordinary events, leaving one slot for an event such as a button release and one more for a loss of focus. When the [host](../../tools/gui/native/src/host.rs#L409-L422) is ready for input, it checks for a pending cancellation with `take_cancel()` before reading the front of the queue.

The experiment adds one cancellation to the 2,004 events in the GUI test [`motion_bursts_preserve_order_and_terminals`](../../tools/gui/native/src/input.rs#L627-L646) and puts that cancellation in the same queue as the other events. We use 256 slots to match the GUI and 32 to try a shorter queue. Each slot holds one `i64` event ID.

| Event IDs | Action | Effect on the queue |
| --- | --- | --- |
| 0 through 999 | Move the mouse 1,000 times | Replace the previous position on each successive movement. Keep 999. |
| 1000, 1001 | Turn the wheel, then move the mouse again | The wheel event keeps the two movements apart, so both 999 and 1001 survive. |
| 1002 through 2001 | Press Enter 1,000 times | Append events until two slots remain free. |
| 2002 | Release the button (`Up`) | Append the release, leaving one slot free. |
| 2003 | Cancel the gesture | Insert the cancellation at the front, filling the queue. Process it first. |
| 2004 | Lose focus (`Blur`) | Append the event in the slot that just opened up, then drain the queue from the front. |

## How the three methods handle consecutive movements

| Method | Inserting and removing at the front | What happens on each movement from 1 through 999 |
| --- | --- | --- |
| `shift` | Shift IDs right or left to keep the front at array index zero. | Decrement the count, append the new ID and restore the count. |
| `deque` | Update the front index and count in a cursor. | Use `plan_pop_back` to find the slot to read and `plan_push_back` to find the slot for the new ID. |
| `update` | Same as `deque`. | Save the slot used for ID 0 in `last_move` and overwrite that slot with each new ID. |

An in-place update works when the previous movement is still at the back and the program knows its slot. In this input, no other event or removal interrupts movements 0 through 999. Each time, `update` checks that the saved slot still contains the preceding ID. The count stays constant, saving 999 removals and 999 insertions at the back. Wheel event 1000 ends the run. Movement 1001 gets a new slot, preserving 999 before the wheel event.

## Check the order and counts

In a 32-slot queue, two movements, a wheel turn, `Up` and `Blur` take five slots. The first 27 Enter presses (1002 through 1028) fit and the remaining 973 are skipped. Including the cancellation already processed, the total comes to 33 events.

| Slots | IDs read from the front, in order | Enter presses accepted | Enter presses skipped |
| ---: | --- | ---: | ---: |
| 32 | 2003 → 999 through 1028 → 2002 → 2004 | 27 | 973 |
| 256 | 2003 → 999 through 1252 → 2002 → 2004 | 251 | 749 |

The program checks each ID in this order and each of the 999 IDs just before replacement. At either capacity, the processed, replaced and skipped events add up to 2,005.

Run the following command from the repository root. With `check` or no arguments, the program tries all three methods and prints `(events processed, Enter presses skipped)` for 32 slots and then 256 slots.

```sh
cerune run experiments/timing/deque_workload.ceru -- check
cerune project test --manifest experiments/timing/Cerune.toml --tests experiments/timing/Cerune.test.toml --allow-read experiments/timing --case deque-workload
```

```text
(33, 973)
(257, 749)
```

Supply a method and a capacity to check one case and print one line. All three commands below print `(257, 749)`. Replace `256` with `32` to try the shorter queue.

```sh
cerune run experiments/timing/deque_workload.ceru -- shift 256
cerune run experiments/timing/deque_workload.ceru -- deque 256
cerune run experiments/timing/deque_workload.ceru -- update 256
```

## Count the IDs moved within the array

Count one move each time the program copies a queued ID into another slot. With `N` slots, `shift` moves `N − 1` IDs right to insert 2003 at the front and just as many left to remove it. Appending 2004 fills the queue again. Draining it from the front moves `N − 1, N − 2, …, 0` IDs left on successive removals. The total is `2 × (N − 1) + N × (N − 1) / 2` moves, or 558 for 32 slots and 33,150 for 256 slots.

Both `deque` and `update` use [`std:collections::deque`](../../src/standard/collections_deque.ceru). The last slot in the array receives 2003 and becomes the front. Removing 2003 returns the front to index zero, and 2004 goes into that same last slot. The number of queued IDs moved is zero.

All three methods use one array of IDs. Its elements occupy 256 bytes for 32 slots or 2,048 bytes for 256 slots. The executor also uses memory for work such as function calls and return values.

## Measuring time and allocations on the same inputs

Build the [two measurement programs](README.en.md#checking-array-types-in-the-vm). Pass the method and capacity to each program after `--`. Each run reads the same arguments and checks the order of the inputs and the final output.

```powershell
$src = 'experiments/timing/deque_workload.ceru'
$expected = New-TemporaryFile
try {
    foreach ($n in 32, 256) {
        $line = if ($n -eq 32) { '(33, 973)' } else { '(257, 749)' }
        [IO.File]::WriteAllText($expected.FullName, "$line`n", [Text.UTF8Encoding]::new($false))
        foreach ($route in 'hir', 'mir', 'ssa', 'vm') {
            foreach ($mode in 'shift', 'deque', 'update') {
                Write-Output "$route $n $mode"
                $options = @('--route', $route, '--program', $src, $expected.FullName, '--', $mode, $n)
                ./target/array-time.exe @options
                if ($LASTEXITCODE) { throw 'time' }
                ./target/array-count.exe @options
                if ($LASTEXITCODE) { throw 'count' }
            }
        }
    }
} finally {
    Remove-Item -LiteralPath $expected.FullName
}
```

## Results

We ran [`00af4eaa`](https://github.com/Cerune-Lang/Cerune/tree/00af4eaa8c6a22ab3bfe8878d982464bbea9a6e2/experiments/timing) on Windows x64 with logical processor 16 of a Ryzen 9 5950X and optimized Rust 1.98.0 builds. Each value is the median of ten runs after three warm-ups for that configuration.

The first table gives **executor / whole command** in milliseconds. The executor starts with prepared instructions and runs through output string construction. MIR and SSA validate the instructions on every call. For the whole command, we timed Node.js `spawnSync` from process launch to completion for `cerune run`, `run-mir`, `run-mir --ssa` and `run-vm`. This includes reading the source and compiling it. Both measurements check the output after the timer stops.

| Route | Slots | `shift` | `deque` | `update` |
| --- | ---: | ---: | ---: | ---: |
| HIR | 32 | 42.574 / 84.379 | 181.092 / 234.034 | 35.539 / 76.384 |
| HIR | 256 | 351.278 / 359.429 | 216.021 / 259.159 | 67.671 / 107.041 |
| MIR | 32 | 16.341 / 57.171 | 70.324 / 109.204 | 13.782 / 55.417 |
| MIR | 256 | 116.020 / 158.260 | 80.563 / 123.885 | 25.629 / 64.568 |
| SSA | 32 | 29.973 / 83.452 | 105.108 / 160.876 | 25.266 / 80.505 |
| SSA | 256 | 187.996 / 259.008 | 122.069 / 179.304 | 41.034 / 115.280 |
| VM | 32 | 9.593 / 51.634 | 49.265 / 89.079 | 8.019 / 48.153 |
| VM | 256 | 75.555 / 123.922 | 52.633 / 98.928 | 15.576 / 56.784 |

The next table gives **allocation calls / peak live bytes above the starting level** per executor run. After timing, we ran the same input with the [Rust allocation counters](allocations.rs). Each reallocation counts as one call. The totals include storage for standard module calls and return values.

| Route | Slots | `shift` | `deque` | `update` |
| --- | ---: | ---: | ---: | ---: |
| HIR | 32 | 80,820 / 17,373 | 331,221 / 30,220 | 64,558 / 30,009 |
| HIR | 256 | 677,338 / 28,124 | 386,331 / 40,971 | 120,116 / 40,760 |
| MIR | 32 | 15,486 / 36,906 | 40,675 / 38,972 | 15,701 / 38,601 |
| MIR | 256 | 48,304 / 36,906 | 46,053 / 49,723 | 21,079 / 49,352 |
| SSA | 32 | 107,784 / 1,396,370 | 277,336 / 1,396,370 | 93,525 / 1,396,370 |
| SSA | 256 | 572,589 / 1,396,370 | 316,541 / 1,396,370 | 132,730 / 1,396,370 |
| VM | 32 | 1,688 / 13,341 | 48,489 / 21,948 | 2,535 / 21,737 |
| VM | 256 | 34,506 / 24,092 | 58,123 / 32,699 | 12,169 / 32,488 |

With 32 slots, moving 558 IDs in `shift` took less time than repeatedly removing and reappending the last ID in `deque`. With 256 slots, the cost of moving 33,150 IDs reversed the ranking on all four routes.

The input starts with 1,000 consecutive mouse moves. Reusing the same slot during that burst made `update` fastest at both capacities. With 256 slots on the VM, it allocated fewer times than `deque`, but its peak exceeded `shift` by 8,396 bytes. For short queues or isolated moves, try the event counts and ordering of your own application.
