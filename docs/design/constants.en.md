# Compile-time constants

[日本語](constants.ja.md)

## Name a value and use it in an expression

Declare a constant at file scope with `const`, a name, a type and an initializer. The compiler computes the value. Functions, expressions and field defaults can refer to constants declared later in the same file.

```cerune
const STEP: u64 = 64;
const LIMIT: u64 = STEP * 2;
fn capacity() -> u64 { return LIMIT; }
print(capacity()); // 128
```

The Rust API `compile(&str)` accepts the example above. To share a constant across files, write `pub const LIMIT: u64 = 128;` and refer to it as `settings::LIMIT` from the importing file. For declarations with `pub`, load the entry file with `modules::load`.

| Area | Syntax and behavior |
| --- | --- |
| Values | All integer types, `f32`, `f64`, `bool`, `string`, fixed arrays, tuples, structs, enums and combinations of these |
| Initializers | Literals, constants, arithmetic, comparisons, bitwise operations, explicit conversions, short circuiting, `match` expressions, `byte_len`, `array_len`, `concat`, array construction and indexing, field initialization, updates and access. The development compiler also accepts `if` expressions and calls to `const fn` functions. |
| Runtime operations | Read runtime variables, call ordinary functions and produce output in functions or executable statements. |
| Names | The declaration fixes the value. The compiler reports names that collide with types, functions, aliases, variables or parameters in the same file. |
| Visibility | Constants are private to their file by default. A `pub const` uses public types. Its initializer may use private constants. |

An ordinary immutable binding evaluates its initializer at runtime. Each use of a constant receives the value calculated during compilation. Mutating an array or record copied from a constant affects only that copy. Strings retain their exact UTF-8 bytes, including NUL, CR and LF.

## Compute an array length with a function (development compiler)

Use `const fn` to write a calculation that you can call both in a constant initializer and at runtime. In this example each row needs two slots, plus one spare slot for the whole array if requested. The call `slots(1, true)` returns 3. Name that result `COUNT` to use it in the array type `[i64; COUNT]`.

```cerune
const fn slots(rows: i64, spare: bool) -> i64 {
    let pairs: i64 = rows * 2;
    return if spare { pairs + 1 } else { pairs };
}

const COUNT: i64 = slots(1, true);
values: [i64; COUNT] = [10, 20, 30];
print(array_len(values)); // 3
```

In the development compiler, [`const fn` (#678)](https://github.com/Cerune-Lang/Cerune/issues/678) can [take and return strings, fixed arrays, records and enum values (#747)](https://github.com/Cerune-Lang/Cerune/issues/747).

| Purpose | Syntax |
| --- | --- |
| Specify parameter and result types | Use integers, `f32`, `f64`, `bool`, `string`, and combinations of these types in fixed arrays, records and enums. Arrays can nest, as in `[[i64; 3]; 2]`. Use `return` to supply the result. |
| Remember an intermediate result | Declare a local with `let pairs: i64 = rows * 2;`. The `let` prefix is optional. Mark the local `mut` to assign a new value later. |
| Build and inspect a string | Use `concat(a, b)` to join two strings and `byte_len(text)` to count UTF-8 bytes. The `==` and `!=` operators compare all bytes, including any after NUL. |
| Inspect an array | Use `array_len(a)` for the length and `a[i]` for an element. The `==` and `!=` operators compare arrays of the same type in index order. |
| Read and construct a record | Read a field with `previous.number`. Use `Packet { number: previous.number + 1, label: previous.label, readings: readings }` to build a new packet. |
| Construct and read an enum value | Write `PacketStatus::Need { bytes: 3 }` to record the number of bytes still needed. In a `match` expression, the arm `PacketStatus::Need { bytes: n } => n` retrieves that number. |
| Update an array | Assign to `a[i]` or `a[i][j]` in a local array declared with `mut`. Updating a local copy of an argument preserves the caller's original value. |
| Choose a branch or repeat a calculation | Use `if` statements and expressions, `while`, a `for` loop with an initializer, condition and update, `for … in` over fixed arrays, `break` and `continue`. |
| Read the elements in order | Use `for (value: infer in values)` to receive each element by value. Use `for (i: i64, value: infer in values)` to receive the index too. The loop evaluates the array once at the start. It reads those initial values even if the body updates the original array. |
| Share calculations | Read constants of any supported parameter type. Call other `const fn` functions directly by name. Use `pub const fn` to make a function available to other files. |

Every field of a record or any enum variant must have a type supported as a constant function parameter. Use an ordinary `fn` to work directly with tuples or dynamic arrays.

An array length must be a positive integer. See [array lengths and constant dependencies](constant-array-lengths.en.md) for accepted values and the checks the compiler makes when resolving a type.

For an enum, see `COUNT` in [match_values.ceru](../../examples/match_values.ceru). The `match` expression tries patterns in order and evaluates a guard only when its pattern matches. A positive value inside `Some` supplies the array length. The other cases give 1. The example uses 2.

## Build a constant table and check it with the same function at runtime

[packet_sizes.ceru](../../examples/packet_sizes.ceru) adds a two-byte header to each payload and pads the packet to a multiple of four bytes. The function `packet_size` divides the total by four and passes the quotient and a Boolean indicating whether there is a remainder to `block_count`. A remainder requires one more block.

| Payload (bytes) | Including header (bytes) | Blocks | Packet size (bytes) |
| ---: | ---: | ---: | ---: |
| 0 | 2 | 1 | 4 |
| 1 | 3 | 1 | 4 |
| 2 | 4 | 1 | 4 |
| 3 | 5 | 2 | 8 |

Run `cerune run examples/packet_sizes.ceru`. The first line shows the value of `TABLE` computed at compile time, `[4, 4, 4, 8]`. The runtime loop calls the same `packet_size` function four times and prints `true` on the next line when all four results match the table.

## Find the starting offsets of four packets

[packet_offsets.ceru](../../examples/packet_offsets.ceru) takes the four packet sizes from the previous example as an array. The first packet starts at offset 0. Adding each packet's size to its starting offset gives the next offset. The final sum gives the total byte count, so the function returns five values.

```cerune
const fn packet_offsets(sizes: [i64; 4]) -> [i64; 5] {
    mut offsets: [i64; 5] = [0, 0, 0, 0, 0];
    for (mut i: i64 = 0; i < array_len(sizes); i = i + 1) {
        offsets[i + 1] = offsets[i] + sizes[i];
    }
    return offsets;
}

const SIZES: [i64; 4] = [4, 4, 4, 8];
const OFFSETS: [i64; 5] = packet_offsets(SIZES);
print(OFFSETS);
```

Run `cerune run examples/packet_offsets.ceru`. After printing the table computed above, the example calls the same function twice at runtime.

| Output | What it tells you |
| --- | --- |
| `[0, 4, 8, 12, 20]` | The compiler computed `OFFSETS`. The first four entries give starting offsets. The final entry gives the total size of 20 bytes. |
| `true` | After copying `SIZES` into `sizes`, the program checks `packet_offsets(sizes) == OFFSETS` at runtime. |
| `[0, 4, 12, 16, 24]` | Setting `sizes[1] = 8;` adds four bytes to the second packet. The third packet now starts at offset 12 instead of 8. |
| `[4, 4, 4, 8]` | The original `SIZES` still holds the four packet sizes after the update to its copy. |

## Build packet labels from a station name and a measurement

[packet_labels.ceru](../../experiments/images/packet_labels.ceru) builds labels for temperature (`気温`) and wind (`風`) readings from a station in Tokyo (`東京`). The function `packet_label` uses `concat("東京\0", kind)` to put one NUL byte between the station name and the measurement. The function `packet_labels` replaces each measurement in a copy of `KINDS` with its label and returns a `[string; 2]` array.

Run `cerune run experiments/images/packet_labels.ceru` to see the five lines below. Printing the array shows NUL as `\0` so you can see where the station name ends.

| Output | What it tells you |
| --- | --- |
| `["東京\0気温", "東京\0風"]` | The compiler computed `LABELS` by calling `packet_labels(KINDS)`. Both labels begin with six bytes for `東京` and one byte for NUL. |
| `23` | `label_bytes` adds the lengths returned by `byte_len`. With six bytes for `気温` and three for `風`, the total is `(7 + 6) + (7 + 3) = 23` bytes. |
| `true` | The runtime comparison `packet_labels(KINDS) == LABELS` confirms that both labels match the ones computed at compile time. |
| `["東京\0気温", "東京\0雨"]` | The program copies `LABELS` into `changed` and replaces the second label with `packet_label("雨")` for rain. |
| `["東京\0気温", "東京\0風"]` | The second label in the original `LABELS` still ends in `風`. |

## Keep the last two temperatures in a packet

[packet_record.ceru](../../experiments/images/packet_record.ceru) groups a packet number (`number`), a measurement label (`label`) and the two latest temperatures (`readings`) in a `Packet` record. Packet 7 holds 18 and 20 degrees. When the station reports 21 degrees, packet 8 should hold 20 and 21.

The function `next_packet` copies `previous.readings`, moves 20 from the right slot to the left and writes 21 on the right. It adds one to the packet number, keeps the label and returns a new `Packet`.

Run `cerune run experiments/images/packet_record.ceru` to see the following three lines.

| Output | What it tells you |
| --- | --- |
| `{number: 8, label: "東京\0気温", readings: [20, 21]}` | The compiler built this packet with `const SECOND: Packet = next_packet(FIRST, 21);`. |
| `true` | At runtime the program copies `FIRST` into `current` and updates it with `current = next_packet(current, 21);`. Every field matches `SECOND`. |
| `{number: 7, label: "東京\0気温", readings: [18, 20]}` | The original `FIRST` still holds both readings from packet 7. |

## Find how many bytes of a packet are still missing

[packet_status.ceru](../../experiments/images/packet_status.ceru) simulates receiving an eight-byte packet. The function `packet_status` builds an enum value from the number of bytes received. After five bytes it returns `PacketStatus::Need { bytes: 3 }`. After all eight it returns `PacketStatus::Complete {}`.

The following function checks the status with a `match` expression. The `Need` arm binds the value of `bytes` to `n` and returns it. The `Complete` arm returns zero.

```cerune
enum PacketStatus {
    Need { bytes: i64 },
    Complete,
}

const fn missing_bytes(status: PacketStatus) -> i64 {
    return match status {
        PacketStatus::Need { bytes: n } => n,
        PacketStatus::Complete {} => 0,
    };
}
```

Run `cerune run experiments/images/packet_status.ceru` to see these five lines.

| Output | What it tells you |
| --- | --- |
| `Need{bytes: 3}` | `PARTIAL` is the status after receiving five bytes. The packet still needs `8 - 5 = 3` bytes. |
| `Complete{}` | `COMPLETE` is the status after receiving all eight bytes. |
| `[3, 0]` | The compiler called `missing_bytes` on both values to build the array `REMAINING`. |
| `true` | At runtime, after five bytes arrive, the program checks that the missing byte count equals `REMAINING[0]`. |
| `true` | Adding the last three bytes gives a status equal to `COMPLETE`. |

## Which expressions does the compiler check and which does it evaluate?

`const SIZE: i64 = if true { 4 } else { 1 / 0 };` gives 4. Both `if` and `match` evaluate only the selected result, and `false && (1 / 0 == 0)` skips the right operand. The compiler checks names, types, permitted operations and cycles throughout the expression, including skipped branches. For example, replacing `1 / 0` with `SIZE` creates a cycle because the initializer refers back to itself. The compiler also reports cycles between functions declared with `const fn`.

Change only `true` to `false` in the original declaration. The compiler reports `division-by-zero` at `1 / 0` even if `SIZE` is unused. It evaluates each constant independently and checks integer overflow, invalid conversions and out-of-range indices before program output or writes to a destination file. For a failure at runtime, the diagnostic points to the failing operation and earlier output remains visible.

Evaluation uses the VM's numeric operations, conversions and bounds checks. Floating-point operations round at their declared precision. Negative zero, infinities and NaN remain values. NaN payloads and memory layout depend on the implementation. Constants containing strings retain the explicit-target and byte-output rules after evaluation.

### How much work can one initializer perform?

| What the compiler counts | Current limit in the development compiler |
| --- | --- |
| Longest chain of constant and `const fn` declarations, including any previously evaluated part of the chain | 128 levels |
| Nodes in an expanded expression, including defaults | 100,000 per declaration. A record expands only the field defaults it uses. |
| Bytecode instructions executed for an initializer containing a `const fn` call | 100,000 per initializer. The total includes instructions executed in called functions and each repetition of a loop. |
| Record and enum fields constructed or copied in a `const fn` and its compiler-generated helpers | 100,000 per initializer. Count each execution of an instruction, including every iteration of a loop. |
| Sum of array lengths along the indices of each element assignment | 100,000 per initializer. Add the length at each level whether or not the implementation copies the array. |
| Record fields, enum fields and fixed array elements in one value used by a `const fn` | 100,000 in total, calculated from the type. Count each field and array element at every level of nesting. |
| Type nesting depth in a `const fn` | Up to 128 levels along the longest path. Following `readings` gives three levels, `Packet` → `[i64; 2]` → `i64`. |
| Total bytes produced by `concat` inside a `const fn` and functions it calls | 64 MiB per initializer. Count every result, including intermediate strings created in loops and in compiler-generated helper functions. |
| Total string bytes in the final value of an initializer that calls a `const fn` | 64 MiB per initializer. Count each occurrence of a string, even when several array elements hold the same string. |

For `TABLE`, a single count covers the construction of all four elements and every call to `packet_size` and `block_count`. Evaluation can finish on instruction 100,000. If it needs another instruction, the compiler stops at that instruction. A runtime call to the same function runs as an ordinary function call.

Computing `OFFSETS` requires four assignments to an array of length 5, so the sum of lengths is `5 × 4 = 20`. If `a` has type `[[i64; 3]; 2]`, each assignment `a[i][j] = x;` adds the outer length 2 and the inner length 3, for a total of 5. Evaluation stops at the assignment that would take the sum above 100,000. Run `cerune emit-ir examples/packet_offsets.ceru` to see the number of instructions executed in `evaluation steps=`. The development build used here reported `evaluation steps=111` for this example.

For the same type `[[i64; 3]; 2]`, the compiler counts the elements of the entire array by adding the two rows and all three elements in each row. That gives `2 + 2 × 3 = 8` elements. A `Packet` counts as five items, three fields (`number`, `label` and `readings`) plus the two elements in `readings`.

Run `cerune emit-ir experiments/images/packet_status.ceru` with the development compiler to compare `PARTIAL` and `COMPLETE`. The field `$tag` identifies the active variant and `$Need$bytes` holds the `bytes` field of `Need`. The two fields hold 0 and 3 for `PARTIAL`, and 1 and 0 for `COMPLETE`. The compiler initializes the unused `bytes` field to zero for `Complete`. Both variants count as two fields when measuring the type. Each instruction that constructs or copies a `PacketStatus` also counts two fields.

When copying a record, the VM counts `readings` as one reference to the array. Reading a `Packet` therefore adds three fields, `number`, `label` and `readings`. Run `cerune emit-bytecode experiments/images/packet_record.ceru` to find `load 0` at the start of `next_packet`. This instruction reads the `previous` argument.

Now consider two packets grouped in `type Pair { earlier: Packet, later: Packet }`. Each row shows how much one execution of the VM instruction adds to the field count.

| VM instruction | `emit-bytecode` output | Fields added |
| --- | --- | --- |
| `Construct` | `construct`, `construct.from_base` | Constructing a `Pair` adds both direct fields, `earlier` and `later`, including any inherited via `..base`. Each instruction that constructs a `Packet` adds three. |
| `Load` | `load` | Reading a `Pair` from a variable adds its two direct fields and the fields of both nested packets, `2 + 2 × 3 = 8`. |
| `Index` | `array.get` | Reading a `Pair` from an array adds eight fields, just like `Load`. |
| `ArrayAssign` | `array.assign` | Updating one element of `[Pair; 4]` counts a copy of the entire row. Multiply its length by the field count for one `Pair`, giving `4 × 8 = 32`. |

In the [repeated read test](../../tests/constants/functions.rs), `copies` executes `snapshot: Table = data;` in a loop. A `Table` has ten rows, each holding six `Cell` records with three fields apiece. Counting the fields that hold the rows and cells as well gives `10 × (1 + 6 × (1 + 3)) = 250` fields per read.

In the development build tested here, each iteration read the `Table` once in `copies` and three times in a compiler-generated helper. That adds `250 × 4 = 1,000` fields per iteration. The declaration `const N: i64 = copies(TABLE, 100);` finishes at exactly 100,000 fields. Changing the count to 101 stops evaluation at `data` in `snapshot: Table = data;`. At runtime, `print(copies(TABLE, 101));` prints `101`.

For `LABELS`, the two calls to `concat` produce 13 and 10 bytes, for a total of 23 bytes. Suppose the function instead builds the 13-byte label once, stores it in `name` and returns `[name, name]`. The compiler counts 13 bytes of concatenation and 26 bytes in the result.

To inspect the call sequence, make a copy of `packet_sizes.ceru` and replace the `return` statement in `block_count` with `return full / 0;`. Evaluation fails on the first element of `TABLE`, and the `division-by-zero` diagnostic points to `full / 0`. The diagnostic gives the constant name, failure reason, function and instruction count, followed by the call sites. Each `call` entry identifies a file by its `source` number and a byte range by `bytes`. Follow the entries in order from `packet_size(0)` to `block_count(…)`.

## Read the calculation recorded by the compiler

Run `cerune emit-ir examples/packet_sizes.ceru` to inspect the expressions and their computed values.

| Output | What to look for |
| --- | --- |
| `const %TABLE@` | The initializer followed by the computed array and `[compile-time]`. |
| `evaluation steps=` | The number of instructions executed for an initializer containing a `const fn` call. In the development build used for this example, `TABLE` produced `evaluation steps=120`. |
| `const fn %packet_size@` | A function available to constant expressions. The number after its name matches the target number at its call sites. |
| `const %name@ID => value` | The declaration and computed value associated with a use of a constant. |

The compiler registers names and types, checks declarations and evaluates the required expressions and functions in the VM. Cerune IR records each constant's type, initializer, value and source span. Each use has the constant ID and its own `NodeId` and `Span`. Bytecode and generated artifacts use the computed value. The names preserved in debug information depend on the target format.

The table shows the IR and VM format versions the development compiler uses to save each example. On loading, the reader evaluates the initializers again and compares the results with the saved values. Each fixed array dimension can hold [1 to 128 elements](owned-routes.en.md#supported-programs).

| Example | IR | VM |
| --- | ---: | ---: |
| [Compute packet sizes and offsets as arrays of integers](owned-routes.en.md#rechecking-a-table-computed-with-functions) | 65 | 58 |
| [Pass an integer selected by `match` to a `const fn` in the same initializer](owned-routes.en.md#pass-the-selected-integer-to-a-constant-function) | 66 | 59 |
| [Use a `const fn` to build packet labels and return an array of strings](../../experiments/images/packet_labels.ceru) | 67 | 60 |
| [Take a `Packet` with an array of temperatures and return the next `Packet`](owned-routes.en.md#reload-a-packet-of-temperature-readings) | 68 | 61 |
| [Return a `PacketStatus` and use `match` in another `const fn` to find the missing byte count](../../experiments/images/packet_status.ceru) | 69 | 62 |

## Examples and validation

- [constants.ceru](../../examples/constants.ceru) covers typed constants, forward references, functions, record updates, independent copies and short circuiting.
- [modules/constant_settings.ceru](../../examples/modules/constant_settings.ceru) publishes settings and keeps a calibration constant private.
- [modules/constants.ceru](../../examples/modules/constants.ceru) uses imported constants to construct new values.

Tests compare known output across the VM, C, LLVM, QBE, WAT, Windows and Linux assembly and internal objects. The checks cover C and LLVM with and without optimization, special floating-point values and runtime failures at constant use sites. Other tests check compilation failures, visibility, shared dependencies, unused constants and the source locations recorded in IR.
