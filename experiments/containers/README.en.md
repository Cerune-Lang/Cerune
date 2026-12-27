# Compare the same program on Ubuntu, Debian and Alpine

[日本語](README.md) · [Experiments](../README.en.md) · [Native build](../../docs/design/native-build.en.md)

What happens when you move a Linux executable to another distribution? This experiment follows a [seven-argument function](../../examples/ir_stages/native_calls.ceru) through compiler startup, code generation, linking and execution. Docker is optional. Regular development and CI keep their existing commands.

## Results

Tested on 2026-12-27 with Docker Engine 29.10.2, Linux x86-64 and the Cerune v0.12.0 GNU kit. A match means byte-for-byte equality with the expected UTF-8 stdout and exit code 0.

| Check | Ubuntu 24.04.5 | Debian 13.8 | Alpine 3.25.1 |
| --- | --- | --- | --- |
| C library and GCC | glibc 2.39 / 13.3.0 | glibc 2.41 / 14.2.0 | musl 1.2.6 / 15.2.0 |
| Start the GNU kit | OK | OK | GNU loader absent, shell exit 127 |
| HIR, MIR, SSA, VM and FFI | All four agree | All four agree | Unavailable |
| Replay saved IR and VM | Matched 4 images from Debian | Matched 4 images from Ubuntu | GNU kit unavailable |
| Run the unchanged executable linked from the Object on Ubuntu | Match | Match | GNU loader absent, 127 |
| Build the same C, ASM and Object locally with GCC | Three matches | Three matches | Three matches |

- C, LLVM IR, QBE IL, WAT, ASM and Object emitted on Ubuntu and Debian matched byte for byte. The LLVM IR, QBE IL and WAT checks cover emission only.
- The Ubuntu ELF requests `/lib64/ld-linux-x86-64.so.2`. Alpine lacks this file. The check combines executable presence and mode, ELF `PT_INTERP`, loader availability and shell status. [Linux execve](https://man7.org/linux/man-pages/man2/execve.2.html) can return `ENOENT` for a missing interpreter.
- The shared Object had SHA-256 `c12ad9957e5f4de1ffb0a189b491c756f6d64b6e36afd61def20e2ef31bdad4e`. Linking it on Alpine selected `/lib/ld-musl-x86_64.so.1` and a direct dependency on `libc.musl-x86_64.so.1`. This result covers one program. The [supported distributions](../../docs/distribution/compiler/README.en.md) and Clang policy for `build native` are unchanged.
- Repeated `cc program.s -lm` runs left different temporary object names in the ELF string table on all three systems. Within each system, `.text` and `.rodata` matched. Using `assembled.o` in the [link step](link.sh) made the entire executable reproducible in our repeat runs.

## Run it

Use Python 3.11 or later with its standard library, and a local Docker engine for Linux x86-64 containers. Run from the Cerune root. Substitute `python3` for `python` if needed.

1. Create `target` if needed. Save the [GNU kit](https://github.com/Cerune-Lang/Cerune/releases/download/v0.12.0/cerune-kit-0.12.0-x86_64-unknown-linux-gnu.tar.gz) as `target/kit.tar.gz`. [engine.py](engine.py) checks the size and SHA-256.
2. Run `python -B experiments/containers/compare.py images`. For each of the three [digest references](https://docs.docker.com/engine/containers/run/#image-digests), run `docker pull --platform linux/amd64 <reference>`.
3. Check startup, four execution routes, the math function, failures and generated artifacts.

```sh
python -B experiments/containers/compare.py run target/kit.tar.gz target/base.json
```

For linking, use the two commands below. Only a Dockerfile goes to the builder. The `prepare` step fetches GCC, development headers and binutils from distribution repositories. Package updates can change a fresh build. Retain the local images and their ID file to repeat the same experiment.

```sh
python -B experiments/containers/compare.py prepare target/compilers.json
python -B experiments/containers/compare.py run target/kit.tar.gz target/linked.json --toolchains target/compilers.json
```

The `run` command uses local images only. It executes linked programs in the original minimal images. Choose a fresh report name on every run. To test just the checks on the host, run `python -B experiments/containers/test_compare.py -v`.

## Read the report

| JSON field | What to check |
| --- | --- |
| `inputs`, `experiment` | SHA-256 of inputs and procedures. Core examples normalize CRLF to LF. Project files keep the original bytes. |
| `startup`, `libraries` in each environment | OS, image, loader and library hashes. The Alpine startup failure appears here. |
| `execution.programs` | Division by zero after two lines of output at node 3, bytes 168..183. An intentionally missing library produces empty stdout and `ffi-load-failed` at node 1, bytes 75..96. Both exit with 1. |
| `replay.built_on`, `replay.results` | The system that built the images, format versions, the SHA-256 of each image and stdout, the exit status and the diagnostic |
| `execution.hypot`, `linked.ffi` | Math, mixed integer and floating-point arguments, byte transfers. Compare output with tracing on and off, then compare call order, sites and results on four routes. |
| `execution.projects`, `execution.luve_exports_sha256` | With `--projects`, run counts per project and the SHA-256 of all eight Luve replies per route. One session counts as one run. |
| `emitted`, `linked` | Artifact hashes, GCC and ld versions, requested ELF interpreter and direct libraries, executable and output hashes. |

The [byte transfer](../../examples/ffi/bytes.ceru) succeeds with four bytes, then C returns -7 after processing two. The check covers the partial result and release code 0. Any unexpected result stops the comparison. Only completed comparisons produce a report.

## Replay on the other system

On 2026-12-28 we used the same GNU kit on Ubuntu and Debian to save [generic functions](../../examples/generic_functions.ceru) and [division inside a function](../../examples/runtime_failures/function_division.ceru) in both IR and VM formats. We checked the versions (IR 26 and VM 21 for the first case, IR 11 and VM 6 for the second) and the embedded source names and text. With the same source filenames and line endings, all four images were byte-identical across systems.

Each [replay](replay.sh) starts in a fresh container on the other system with the compiler and four images. It checks that the original `.ceru` files are absent. The images themselves contain the complete sources. The report stores SHA-256 hashes for the images and standard output.

- The successful case checks every byte, including the original and replaced Japanese strings, NUL, CR and LF.
- The division case checks both lines printed before the stop, exit status 1, node 3 and UTF-8 offsets 168..183. Both cases match the four routes that run from source.

## Run the same machine code in three environments

Check out [Sashimi](https://github.com/Cerune-Lang/Sashimi/blob/7aaa7109445df4e8ffdd855e4a4d6f863f1b2a1e/cerune/object_pair.ceru) and [Symnexa](https://github.com/Cerune-Lang/Symnexa/blob/6476125efcd8ba8506657af3359af0057414e809/examples/pc32/pair.ceru) at the linked commits alongside Cerune. Run `prepare` above to get GCC and binutils. The `--object-pair` option needs only these two projects. Add `--projects ..` to include the other examples.

```sh
python -B experiments/containers/compare.py run target/kit.tar.gz target/pair.json --toolchains target/compilers.json --object-pair ..
```

On Ubuntu and Debian, HIR, MIR, SSA and the VM run Sashimi to produce two ELF objects. One defines `main`, the other a function that returns 37. Symnexa places the two inputs in each order and patches the jump from `main` to the function. Positions below count bytes from the start of the code.

| Input order | `main` | Destination | Distance from the end of the jump | Total |
| --- | ---: | ---: | ---: | ---: |
| `first.o` → `second.o` | 0 | 16 | +11 | 42 B |
| `second.o` → `first.o` | 32 | 0 | −37 | 37 B |

In reverse order, starting at byte 0 by mistake would still return 37 by going straight to the function. The [comparison](object_pair.py) checks the SHA-256 of both objects, Symnexa's reported entry and displacement, and every byte of the linked code. See `execution.object_pair` in the report.

Each of Ubuntu, Debian and Alpine then runs two builds per order. GCC links the two objects directly in one build. In the other, GCC supplies Linux startup code for Symnexa's output. We use `objcopy` to wrap those bytes in `.text`, extract them again for comparison and check the position of `main` with `nm`. The jumps are relative so the distances survive moving this code. The high LiseOS address is used to verify the reported entry.

All 12 runs returned 37 with empty stdout and stderr. See `linked.object_pair` for executable hashes and exit codes. Alpine receives the objects and linked bytes that matched on Ubuntu and Debian.

## Include related projects

Append `--projects ..` to either `run` command to read the [listed files](projects.py) from sibling checkouts. The five projects together passed 72 checks per distribution on Ubuntu and Debian. Use these revisions because the checks include the registered test totals.

| Revision | Checks across four routes |
| --- | --- |
| [Cordette](https://github.com/Cerune-Lang/Cordette/tree/edf69076ca1faaffb7e060444e3a6684e5ade967) | Discord permissions and mentions, 8 |
| [Paletta](https://github.com/Cerune-Lang/Paletta/tree/1bc84d8dd35bbf33d0c9231abeb7b914144964ac) | JSON, evidence, Native and WAT export comparisons and invalid inputs and array limits, 40 |
| [Luve](https://github.com/Cerune-Lang/Luve/tree/82069503a655625dd485fdcbddd404aeddf55839) | Tool inputs, malformed requests, search continuation and the export summary, 16 |
| [Cisa](https://github.com/Cerune-Lang/Cisa/tree/894b6dea7cf9794cfcfd6f6d938cf4a98d351294) | Nested calls on the virtual CPU, 4 |
| [Nerune](https://github.com/Cerune-Lang/Nerune/tree/1e3404adda57a15db3277b187c40089270274793) | Numerical verification output, 4 |

The [array example](https://github.com/Cerune-Lang/Paletta/blob/1bc84d8dd35bbf33d0c9231abeb7b914144964ac/examples/array_space.ceru) receives a single argument containing 4,096 copies of `7` in a JSON array without spaces. Each of the four routes runs both readers at two array limits, for 16 checks. See `execution.paletta_array_heap` for the limits and stop locations.

| Reader | Prints 4096 | Stops before output with `allocation-limit-exceeded` |
| --- | ---: | ---: |
| Keep all | 196,592 B | 196,591 B |
| One at a time | 8 B | 7 B |

The [two-export test](https://github.com/Cerune-Lang/Paletta/blob/1bc84d8dd35bbf33d0c9231abeb7b914144964ac/Cerune.test.toml) supplies identical stdin to HIR, MIR, SSA and VM. At 2,032 B each printed `match` and `2` on successive lines. At 2,031 B all stopped at the same position before printing, with the same diagnostic. These eight checks bring the array total to 24. See `execution.paletta_array_heap.limits.exports` for both limits and the diagnostic.

Windows gave the same result. The [previous version](https://github.com/Cerune-Lang/Paletta/tree/072cfd822d2470ea866c3c5665e0d152781c3e5e) required 5,280 B to extract the entire list of functions. Paletta now selects values by their positions in the original JSON. These limits cover array storage. Input strings also use memory.

In Luve, run `git submodule update --init -- vendor/Paletta`. The experiment checks the lock and permissions, then allows `luve-exports` to read two fixtures, `native.json` and `wat.json`. It checks the complete reply stream for the [MCP requests](https://github.com/Cerune-Lang/Luve/blob/82069503a655625dd485fdcbddd404aeddf55839/tests/exports.jsonl) in order, including the matched declaration count, empty results for the function name and refusals of direct file access and tool execution. [Replay the earlier 32 checks](https://github.com/Cerune-Lang/Cerune/blob/462add099d4f638ec1e42918347468dca288707f/experiments/containers/README.en.md).

Use reviewed public code. Inputs travel through stdin. Each job uses a non-root user, a read-only root, [loopback only](https://docs.docker.com/engine/network/drivers/none/), a 160 MiB [tmpfs](https://docs.docker.com/engine/storage/tmpfs/), 768 MiB memory, one CPU, 64 processes and a 150-second timeout. The host can swap tmpfs contents to disk. Use the small public test cases only and keep real bots and credentials out of the inputs.
