# Cerune language reference

[日本語](language.ja.md)

This guide covers expressions and statements in Cerune v0.13.0. Examples that require a development compiler are marked. The grammar below also includes type aliases and block spellings from the v0.14.0 development build.

## Grammar

`let` is optional on ordinary bindings, tuple destructuring, `for` initializers, array-iteration bindings and `binding-else`. `let mut total: infer = 0;` and `mut total: infer = 0;` have the same meaning. In an ordinary binding, write a colon after the variable name. Constants, parameters, fields and `for` updates have their own syntax. You can also use `let` as a variable name, as in `let: i64 = 1;`. See [fmt](cli.en.md#source-formatting) for preserve/show/hide policies.

A [Syntax Profile](../design/syntax-profile.en.md) lets a project choose the spellings of `let` and `infer` independently in `[syntax]`. The v0.14.0 development compiler adds `blocks` for block style and `conditions` for [parentheses around the whole condition](../design/syntax-profile.en.md#choosing-parentheses-around-conditions) in `if`, `else if` and `while`. For example, `if n > 0` and `if (n > 0)` test the same condition. The `function_bodies` setting controls [how to write a single return](../design/syntax-profile.en.md#writing-a-function-as-an-expression) in a named function.

Standalone files and projects that omit these settings can mix valid spellings. Every spelling follows the same rules for type inference, name resolution, scope, mutability, evaluation order and stop conditions.

```text
program     := import_declaration* item* EOF
import_declaration := "pub"? "import" STRING "as" IDENT ";"

item        := "pub"? (enum_definition | type_definition | type_alias | function_definition
                       | external_declaration | constant_definition)
             | statement

path        := IDENT ("::" IDENT)*

type_alias  := "type" IDENT ("<" IDENT ("," IDENT)* ","? ">")? "=" type_ref ";"

type_definition :=
    "type" IDENT type_parameters? "{" field_definition ("," field_definition)* ","? "}"

type_parameters := "<" type_parameter ("," type_parameter)* ","? ">"
type_parameter := IDENT (":" ("Integer" | "Float" | "Number"))?
enum_definition := "enum" IDENT type_parameters? "{" variant ("," variant)* ","? "}"
variant     := IDENT ("{" payload_fields? "}")?
payload_fields := (IDENT ":" type_ref) ("," IDENT ":" type_ref)* ","?
variant_path := path ("::" type_arguments)? "::" IDENT
match_statement := "match" expression "{" match_arm ("," match_arm)* ","? "}"
match_arm   := variant_path "{" pattern_fields? "}" ("if" expression)? "=>" block
match_expression := "match" expression "{" match_value_arm ("," match_value_arm)* ","? "}"
match_value_arm := variant_path "{" pattern_fields? "}" ("if" expression)? "=>" expression
pattern_fields := IDENT ":" tuple_part ("," IDENT ":" tuple_part)* ","?

constant_definition := "const" IDENT ":" type_ref "=" expression ";"

field_definition := IDENT ":" type_ref ("=" expression)?

external_declaration :=
    "extern" '"C"' "fn" IDENT "(" parameters? ")" "->" return_type ";"

function_definition :=
    "fn" IDENT generic_parameters? "(" parameters? ")" "->" (value_function | "void" body)
  | "const" "fn" IDENT "(" parameters? ")" "->" value_function

value_function := type_ref (body | "=>" expression ";")

generic_parameters := "<" generic_parameter ("," generic_parameter)* ","? ">"
generic_parameter := type_parameter | "const" IDENT ":" "i64"
generic_arguments := "::<" generic_argument ("," generic_argument)* ","? ">"
generic_argument := type_ref | INTEGER
function_path := path
function_call := function_path generic_arguments? "(" arguments? ")"

parameters  := parameter ("," parameter)* ","?

parameter   := "borrow"? IDENT ":" type_ref

return_type := type_ref | "void"

statement   := binding
             | tuple_binding
             | assignment
             | "print" "(" expression ")" ";"
             | "flush" "(" ")" ";"
             | (function_call | receiver_call) ";"
             | "defer" (function_call | receiver_call) ";"
             | "return" expression? ";"
             | match_statement
             | if_statement
             | while_statement
             | for_statement
             | for_each_statement
             | "break" ";"
             | "continue" ";"

if_statement := "if" expression body ("else" (body | if_statement))?

if_expression := "if" expression value_arm "else" (value_arm | if_expression)
value_arm     := "{" expression "}"

while_statement := "while" expression body

for_statement :=
    "for" "(" (binding_clause | binding_assignment_clause) ";"
    expression ";" binding_assignment_clause ")" body

for_each_statement :=
    "for" "(" ("let"? IDENT ":" type_spec? ",")?
    "let"? "mut"? IDENT ":" type_spec? "in" (expression | borrowed_slice) ")" body

block         := "{" (statement | binding_else)* "}"
indented_body := ":" INDENT (statement | binding_else)+ DEDENT
body          := block | indented_body

binding_else := "let"? variant_path "{" pattern_fields? "}" "=" expression
                "else" (block ";" | indented_body)

binding     := "let"? "mut"? IDENT ":" type_spec? "=" expression ";"
             | "let"? "mut"? IDENT ":" type_ref "=" expression "?" ";"

tuple_binding := "let"? "mut"? tuple_pattern ":" type_spec? "=" expression ";"
              | "let"? "mut"? tuple_pattern ":" type_ref "=" expression "?" ";"
tuple_pattern := "(" tuple_part "," (tuple_part ("," tuple_part)* ","?)? ")"
tuple_part := IDENT | tuple_pattern

binding_clause := "let"? "mut"? IDENT ":" type_spec? "=" expression

assignment  := assignment_target "=" expression ";"

assignment_target := IDENT ("[" expression "]")*

binding_assignment_clause := IDENT "=" expression

type_spec   := type_ref | "infer"
type_ref    := "i8" | "u8" | "i16" | "u16" | "i32" | "u32" | "i64" | "u64"
             | "f32" | "f64" | "bool" | "string"
             | fixed_array_type | dynamic_array_type | path type_arguments?
             | "fn" "(" (type_ref ("," type_ref)* ","?)? ")" "->" return_type
             | tuple_type
tuple_type := "(" type_ref "," (type_ref ("," type_ref)* ","?)? ")"
type_arguments := "<" type_ref ("," type_ref)* ","? ">"

fixed_array_type := "[" type_ref ";" array_length "]"
dynamic_array_type := "[" type_ref "]"
array_length := INTEGER | path

expression  := logical_or

logical_or  := logical_and ("||" logical_and)*

logical_and := bit_or ("&&" bit_or)*

bit_or      := bit_xor ("|" bit_xor)*

bit_xor     := bit_and ("^" bit_and)*

bit_and     := equality ("&" equality)*

equality    := comparison (("==" | "!=") comparison)*

comparison  := shift (("<" | "<=" | ">" | ">=") shift)*

shift       := additive (("<<" | ">>") additive)*

additive    := multiply (("+" | "-") multiply)*

multiply    := unary (("*" | "/" | "%") unary)*

unary       := ("-" | "!" | "~") unary
             | postfix

postfix     := primary suffix*
suffix      := "." IDENT | "[" expression "]" | "." function_call
receiver_call := primary suffix* "." function_call

primary     := if_expression
             | match_expression
             | "fn" path
             | "true"
             | ("i8" | "u8" | "i16" | "u16" | "i32" | "u32" | "i64" | "u64" | "f32" | "f64") "(" expression ","? ")"
             | "convert" "<" type_ref ">" "(" expression ","? ")"
             | "false"
             | INTEGER
             | FLOAT
             | STRING
             | "[" expression ("," expression)* ","? "]"
             | path
             | function_call
             | variant_path "{" (field_value ("," field_value)* ","?)? "}"
             | path "{" field_value ("," field_value)* ","? "}"
             | path "{" ".." expression ("," field_value)* ","? "}"
             | "(" expression ")"
             | "(" expression "," (expression ("," expression)* ","?)? ")"

arguments   := argument ("," argument)* ","?
argument    := expression | borrowed_slice
borrowed_slice := "borrow" IDENT ("." IDENT)* ("[" expression ".." expression "]")?

field_value := IDENT ":" expression
```

A parameter such as `borrow weights: [i64]` reads an array. The development build also accepts a [type alias](../design/type-aliases.en.md). After `type Batch<T> = [T];`, write `borrow weights: Batch<i64>`.

The v0.14.0 development build accepts `borrow` on a [named record](../design/borrowed-records.en.md) such as `type Report { readings: [i64] }`. A call such as `count(borrow report)` reads the original array during the call. A function that returns the record with `return report;` produces an independent value. A borrow can select a local, a parameter, a field or [one array element](../design/borrowed-records.en.md#borrowing-one-record-from-an-array). In `count(borrow reports[i])`, Cerune evaluates `i` once and reads the selected record in place.

Bindings are immutable by default. Only a binding declared with `mut` can be reassigned. Expressions may only refer to bindings declared earlier in the file.

In an ordinary declaration with an initializer, write the type after `:` or request inference with `infer` or `: =`.

```cerune
count: i64 = 42;
single: f32 = 0.1 + 0.2;
double: f64 = 0.1 + 0.2;
value: infer = count * 2;
doubled: = count * 2;
```

`infer` explicitly requests type inference. It is not itself a runtime type.

`value: = expression;` takes its type from the initializer. For array iteration, you can also write `for (value: in values)`. The colon marks a declaration. `let` and `mut` follow the same rules as with explicit `infer`. Write the type on constants, function parameters, return values and fields. See [inference and source positions](../design/infer-omission.en.md).

## Comments

`//` starts a comment that runs to the end of the line. A block comment between `/*` and `*/` can appear inside an expression or span multiple lines. Each `*/` closes the innermost open comment.

```cerune
/* Share twelve cards equally.
   /* Count the cards each player gets. */
*/
print(12 / /* players */ 3);
print("/* text */");
```

The [example](../../examples/formatting/comments.ceru) prints `4` and `/* text */`. Markers inside strings are literal text. Comments act like whitespace, so `a/**/b` gives two names. Leave a space after the division operator in `/ /* players */` because two adjacent slashes start a line comment.

An unterminated comment diagnostic points to the file and the outermost unclosed `/*`. See [how formatting handles comments](../design/formatting.en.md).

## Strings

`string` is a UTF-8 string, written in double quotes. Empty strings (`""`) and Japanese text are supported.

```cerune
mut text: string = "こんにちは";
saved: infer = text;
text = "こんばんは";
print(saved);                  // こんにちは
print(text);                   // こんばんは
print(saved == "\u{3053}んにちは"); // true
```

String contents cannot be changed in place. `mut` permits assigning a different string to that name; previously saved values remain unchanged. Strings can be function parameters and results, struct fields and defaults, and fixed-array elements. Elements of a `mut` string array can be replaced with other strings.

Supported escapes inside strings are:

| Spelling | Value |
| --- | --- |
| `\"` | Double quote |
| `\\` | Backslash |
| `\n` / `\r` / `\t` | Line feed (LF) / carriage return (CR) / tab |
| `\0` | NUL (part of the value, not a string terminator) |
| `\u{...}` | Unicode scalar value written as 1 to 6 hexadecimal digits |

`\u{...}` accepts `0` through `10FFFF`, excluding the surrogate range `D800` through `DFFF`. Invalid escapes and unclosed quotes are diagnosed at the original source location. Physical LF and CR characters are not allowed between quotes in source; use escapes such as `\n` instead.

`==` and `!=` compare the entire UTF-8 byte sequence, including embedded NULs. They distinguish upper and lower case, as well as different Unicode normalization forms such as `"é"` and `"e\u{301}"`. For example, `"a\0b" != "a"` is `true`.

`byte_len(text)` counts UTF-8 bytes. `scalar_count(text)` in `std:string` counts Unicode scalar values and returns an `i64`. `"桜"` occupies three bytes and counts as one scalar, while `"e\u{301}"` occupies three bytes and counts as two. NUL, CR and LF each count as one. `text[i]` reads one UTF-8 byte as `u8` at a zero-based `i64` offset. For example, `"桜"[1]` is `161u8`. A negative index or one at or beyond `byte_len(text)` stops with `integer-conversion-out-of-range` at the subscript expression. Use `str::try_byte_at` to handle an out-of-range index as a value. To convert a string to a number, call a parsing function from `std:num` or `std:num::float` explicitly.

In the v0.14.0 development build, use `next` in [`std:string::scalars`](../design/standard-library.en.md#reading-one-scalar-at-a-byte-offset) to read one Unicode scalar or `fold` to process the string from left to right. The `Scalar` returned through `next("桜", 0)` spans `0..3`. Offset 1 yields `Read::Inside`.

`print` writes the contents unchanged and appends LF. In contrast, textual Cerune IR and bytecode escape line breaks and control characters. Decoded values are kept distinct from the UTF-8 byte range (Span) of the original quoted spelling.

Strings are supported by every output route. LLVM and QBE require [CLI target selection](cli.en.md#llvm-target-selection); omitting it produces a source-located diagnostic before lowering, including strings in unused types, functions, and branches. Direct assembly supports Windows x64 and Linux x86-64; native objects require an explicit target. WAT uses the WebAssembly output host contract.

C emission pairs a data pointer with a byte count. Static content lasts until process exit; dynamic content lasts until its final release. Generated programs using strings set standard output to binary mode on Windows, preventing automatic LF or CR translation. See [String design](../design/strings.en.md) for representation and lifetime details.

### Compare strings in UTF-8 byte order

`std:string::order` compares UTF-8 bytes as unsigned values (`u8`, 0 through 255). At the first difference, the string with the smaller byte comes first. If one string is a prefix of the other, the shorter one comes first. The empty string precedes every nonempty string.

| Function | Result |
| --- | --- |
| `compare(left: string, right: string) -> i64` | `-1` if the left string comes first, `0` for identical bytes and lengths, `1` if the right string comes first |
| `less(left: string, right: string) -> bool` | `true` only when the left string comes first, `false` for equal strings |

```cerune
import "std:string::order" as order;

print(order::compare("add", "address"));  // -1
print(order::compare("海", "海"));        // 0
print(order::compare("a\0b", "a\0a"));    // 1
print(order::less("e\u{301}", "é"));      // true
print(order::less("海", "海"));           // false
```

The byte after NUL decides the order of `"a\0b"` and `"a\0a"`. The first byte of `"e\u{301}"` is `0x65`, so it precedes `"é"`, whose first byte is `0xc3`.

### Concatenating strings

`concat(left, right)` evaluates exactly two strings once from left to right and returns their concatenated immutable contents. NUL, CR/LF, and Unicode spellings retain their exact bytes. It works with function results, arrays, products, enums, defaults, and `const`. The built-in name cannot be redefined as a function.

```cerune
mut text: string = concat("こんにちは、", "世界");
saved: string = text;
text = concat(text, "！");
print(saved); // こんにちは、世界
print(text);  // こんにちは、世界！
```

An empty result uses static storage; every nonempty result allocates. Reassignment releases the old value after evaluating the RHS, allowing self-assignment and use of the old value as an argument. The default live payload budget is 64 MiB, configurable before execution with `--string-heap-limit <bytes>`. Constant evaluation has an independent 64 MiB budget. See the [ownership, lifetime, and failure contract](../design/dynamic-data.en.md).

### Search within a string

These `std:string` functions take zero-based UTF-8 byte offsets in the original string, from `start` up to but excluding `end`.

| Function | Result |
| --- | --- |
| `valid_range(text, start, end)` | True if `0 <= start <= end <= byte_len(text)` and both positions start a Unicode scalar or mark the end of the string. |
| `range_equals(text, start, end, expected)` | True if the entire range equals `expected` byte for byte. Invalid ranges return false. |
| `find_in(text, start, end, needle)` | The first match contained in the range as an `Option<i64>` holding its position in the original string. An empty needle returns `Some(start)`. Invalid ranges and missing matches return `None`. |

```cerune
import "std:string" as str;
text: string = "海|print|printf";
print(str::find_in(text, 4, 14, "|"));        // Some{value: 9}
print(str::range_equals(text, 4, 9, "print")); // true
print(str::valid_range(text, 1, 3));           // false
```

The [field search example](../../examples/string_range.ceru) uses the position returned by a search directly in the next comparison. To extract a string, use `slice(text, start, end)`.

### Joining strings from an array

The `std:string` function `join(borrow parts: [string], separator: string) -> string` places the separator between adjacent elements. Pass all or part of a fixed or dynamic array.

```cerune
import "std:string" as str;
fields: [string; 3] = ["Tokyo", "", "Yokohama"];
print(str::join(borrow fields, ","));       // Tokyo,,Yokohama
print(str::join(borrow fields, ""));        // TokyoYokohama
print(str::join(borrow fields[1..3], "/")); // /Yokohama
```

An empty string still counts as an element. An empty range returns `""`. A single element returns that string. See the [station names example](../../examples/string_join.ceru) and [temporary array costs](../design/strings.en.md).

### UTF-8 byte length

`byte_len(text)` accepts one `string` and returns its stored UTF-8 byte count as `i64`. Its argument is evaluated once.

```cerune
print(byte_len(""));          // 0
print(byte_len("日本語"));    // 9
print(byte_len("\0\r\n"));  // 3
print(byte_len("\u{e9}"));    // 2
print(byte_len("e\u{301}"));  // 3
```

NUL and line endings count as data. No Unicode normalization occurs. This does not count Unicode scalar values, displayed characters, or display width. The result is always `i64`; use an existing explicit conversion to assign it to a smaller integer type.

`byte_len` is reserved as a built-in operation name: defining a function with that name is rejected. Wrong argument counts/types and discarding its result in a call statement produce source-located diagnostics. Variable and function namespaces remain separate. The operation accepts function results, array elements, fields, and defaults.

`byte_len(f())` evaluates `f()` exactly once. Short-circuited operands remain unevaluated. If evaluating the argument fails, for example through an out-of-bounds access, execution stops before reading the length.

## Tuples and destructuring declarations

A function can return several values in a tuple. The [decimal digit example](../../examples/tuple_bindings.ceru) returns the remaining integer and the ASCII code of the last digit.

```cerune
fn split_digit(n: i64) -> (i64, u8) {
    q: = n / 10;
    return (q, u8(48 + (n - q * 10)));
}

(q, digit): = split_digit(123);
print((q, digit));
```

This prints `(12, 51)`. Use nonnegative inputs. Computing the digit before adding 48 keeps the addition in range even for the largest `i64`.

| Notation | Meaning |
| --- | --- |
| `(n)`, `(n,)` | The first groups an expression. The second constructs a single-element tuple whose type also needs a comma, such as `(i64,)` |
| `(a, (_, b)): = value;` | Bind names in a nested tuple. The underscore discards the corresponding value |
| `let mut (x, y): (u8, bool) = (3, true);` | Both names accept reassignment. The optional `let` and the required colon follow the usual declaration syntax |
| `pair._0`, `pair._1` | Read the first or second element. Destructuring gives names to several elements at once |
| `Some { value: (key, _) }` | In a `match` or `binding-else` pattern, take just the first element as `key` when the variant is `Some`. See [splitting fields](../../examples/split_fields.ceru) for the full variant path |

Tuples with the same number of elements in the same order and of the same types have the same type. Named products retain the identity of their declaration even when their fields have the same types. An explicit tuple type supplies the expected type of each element. Tuples of the same type support `==` and `!=`.

A destructuring declaration evaluates its right-hand side once. Tuple construction evaluates elements from left to right, including discarded elements. A stop prevents evaluation of the remaining elements and subsequent statements. The prior output and stop site remain observable. The compiler checks arity at each level and rejects duplicate names in a declaration. To update existing variables, use one target per assignment, such as `x = value;`.

The [line break example](../../examples/line_sizes.ceru) uses `(end, next): (i64, i64) = items::find_range(borrow data, borrow newline)?;`. A binding with `?` requires an explicit success type. For `std:option`, `Some` supplies the positions at the start of the line break and immediately after it. On `None`, the function returns `None` before unpacking the tuple. For `std:result`, the binding unpacks the value in `Ok` or returns `Err` with the same error value and type.

Updating an extracted array preserves the original value. Use `array_copy` to return an owned copy of a borrowed slice. See [lowering and saved programs](../design/product-types.en.md).

## Named product types

`type` defines a named product type that groups several fields into one value. Types have nominal identity, so two types with the same fields are still distinct.

```cerune
type Point {
    x: f64 = 0.0,
    y: f64,
}

point: Point = Point {
    y: 2.0,
};

print(point.x);
```

Every field type is explicit and cannot use `infer`. A field without a default is required when constructing a value. Fields are named, so construction order may differ from definition order. Trailing commas are accepted.

For construction without a base, explicit field expressions are evaluated in source order. Defaults for omitted fields are then evaluated in definition order. Cerune IR exposes this order and whether each value was explicit or came from a default.

`.` accesses a field and may be chained as in `segment.start.x`. Fields cannot be assigned directly. To make a change, construct a new value and reassign the whole `mut` binding.

```cerune
mut point: Point = Point { x: 1.0, y: 2.0, };
point = Point { x: 3.0, y: point.y, };
```

Reassigning the original binding after copying a product value into another binding does not change the earlier value. This is the language-level value rule. Each backend's physical placement and copying remain observable in emitted artifacts.

In `if` and `while` conditions, a `{` after a bare name starts the body. Parenthesize a constructor to read a field directly in the condition. When passing a new value to a function, the call parentheses suffice.

```cerune
type Flags { enabled: bool, }
fn enabled(flags: Flags) -> bool { return flags.enabled; }

if (Flags { enabled: true, }).enabled {
    print(true);
}
if enabled(Flags { enabled: true }) {
    print(true);
}
```

Empty product types, empty construction expressions, and infinitely sized recursion by value are unsupported. Whole-product equality and `print` follow the [aggregate rules](../design/aggregate-values.en.md).

See [Named product type design](../design/product-types.en.md) for the detailed design and backend representations.

### Product update expressions

`Point { ..original, x: 3 }` creates a new `Point` by replacing only `x` in `original`.

- Specify exactly one base first. It is evaluated once and copied, and must have the specified nominal type.
- Evaluate subsequent field expressions in source order. Inherit omitted fields from the base without re-evaluating defaults.
- `Point { ..original }` and trailing commas are supported. The base is evaluated even when all fields are replaced.
- Unknown/duplicate fields, type mismatches, and late/duplicate bases are diagnosed. Direct field assignment is not permitted.
- The original and copied arrays remain independent. Failure skips subsequent expressions and assignment, retaining prior output and the failing expression's location.

See the [syntax and evaluation design](../design/product-updates.en.md) and [example](../../examples/product_update.ceru).

## Dynamic arrays

`[T]` is an owned value with a runtime length. Execute it with `run` / `run-ir` / `run-vm`; inspect it with `emit-ir` / `emit-bytecode` / `emit-c` / `emit-llvm` / `emit-qbe` / `emit-wat`. Build generated C/LLVM/QBE with external tools; LLVM and QBE require an explicit `--target`. Convert WAT to Wasm and run it with output host functions. Use `emit-asm` / `emit-obj` with an explicit Windows/Linux target, then link with external tools.

| Operation | Meaning |
| --- | --- |
| `array_copy(values)` | Create an independent `[T]` from a fixed or dynamic array |
| `array_copy_range(values, start, end)` | Copy a half-open range with i64 bounds, including empty ranges |
| `array_empty::<T>()` | Specify only the element type `T` to create a `[T]` with length and capacity zero. It uses zero bytes of the array budget. |
| `array_repeat::<T>(value, count)` | Create `[T]` with an `i64` count of independent copies of an explicitly typed value |
| `array_append(values, item)` | Return an independent `[T]` with the elements of a fixed array, a dynamic array or a borrowed parameter (development), followed by one item of the same type |
| `array_len(values)`, indexing, display, equality, `for … in` | Existing array rules; compare the same type and iterate an independent entry snapshot |
| `array_capacity(values)` | Evaluate a dynamic array `[T]` once and return its reserved slot count as `i64`. Reading one byte into four slots gives length 1 and capacity 4. |
| `array_reserve(a, total);` | Grow a mutable dynamic array to `total` slots (`i64`). A smaller request preserves capacity. Length and elements stay the same. A negative request stops at the call. |
| `array_try_push(a, item)` | Append one element to a mutable dynamic array variable with a spare slot. Return `true` on success or `false` when full. Evaluate `item` once in either case. |

`[1, 2]` is a fixed array. Write `array_copy([1, 2])` to create a dynamic array or `array_empty::<i64>()` to create an empty integer array. The [`map` implementation](../design/collection-transform.en.md) uses `array_empty::<U>()` with its output element type `U`.

Assigning an array to a variable or passing it by value as an argument, a result or part of a record makes an independent copy, including any nested arrays. A `mut` binding permits element updates and reassignment to a different length. Generic type arguments, modules, records and enums can contain dynamic arrays.

Given `fn size<T>(items: [T]) -> i64`, the compiler infers `T = u8` for `size(array_empty::<u8>())` from the explicit element type.

As of v0.14.0, `array_empty` is a built-in function name. If older code uses this name for a function, constant or type parameter, rename the declaration and its references together. See the [example of renaming an imported function](../design/collection-transform.en.md).

Range copies evaluate source, start, and end once from left to right, then check `0 <= start <= end <= length`. Violations stop with `array-range-out-of-bounds`. Indexed assignment checks each index before later indices or the RHS.

`array_append` evaluates the array and then the item once each. It checks the result length, allocates storage, copies the existing elements in order and copies the new item last. Nested arrays are independent. In `values = array_append(values, item);`, assignment takes place after the result is ready. An array budget failure during copying points to the append expression.

`array_repeat::<T>(value, count)` evaluates value and count once, in that order, then checks that count is nonnegative. Negative counts report `array-length-out-of-range`. Zero still evaluates both expressions and releases temporaries without allocating result storage. Nested dynamic arrays in each element are independent.

Import `"std:bytes" as scan` to search a borrowed byte range. `scan::find(borrow data, borrow needle)` returns the first offset relative to that range as `std:option`’s `Option<i64>`, or `None` for no match. `scan::starts_with(borrow data, borrow prefix)` returns `bool`. An empty pattern matches at offset zero even for empty input.

`scan::read_le(borrow data, offset, width)` reads 1 to 8 bytes in little-endian order within the borrowed range. The offset and width are `i64`. An invalid width, negative offset or short input returns `None` in `Option<u64>`. See [conversions between integers and fixed arrays](../design/standard-modules.en.md).

Set `--array-heap-limit <bytes>` to limit the combined size of live array elements. It defaults to 64 MiB. Use `--string-heap-limit` for strings. A copy needs room for both the original and the new array. Display, length and equality read the original elements directly. Use `array_reserve(a, n)` to reserve space.

Pass a range to a function with `borrow a[start .. end]`. You can lend a dynamic array field directly with [`borrow packet.body.bytes`](../../examples/dynamic_arrays/field_slice.ceru) or [`borrow rows[i].values`](../../examples/dynamic_arrays/indexed_slice.ceru). Indices and range bounds are [evaluated once, left to right](../design/slice-parameters.en.md). Use `array_copy` to keep the elements after the call.

The v0.14.0 development build also accepts a fixed array reached by following field names from a variable. For example, [`borrow graph.edges[0 .. graph.length]`](../../examples/dynamic_arrays/borrowed_fields.ceru) lets a search inspect only the two active entries in three slots. In v0.13.0, bind `edges: = graph.edges;` first and pass `borrow edges[0 .. graph.length]`.

Dynamic arrays in `const` remain unsupported. See the [examples](../../examples/dynamic_arrays/README.en.md) and [ownership and code generation](../design/owned-arrays.en.md).

## Fixed arrays

A fixed array is a value containing a known number of boxes of the same type. `[i64; 4]` means an array with four `i64` boxes.

```cerune
values: [i64; 4] = [2, 4, 6, 8];
print(values[2]);
```

The length is part of the type. For example, a literal for `[i64; 3]` needs three `i64` elements. The compiler reports a different length or element type at the source. To create an empty dynamic array in the development build, supply the element type as in `array_empty::<i64>()`.

An index has type `i64`, and the first index is `0`. In the example above, `values[2]` reads the third value, `6`. A negative index or an index greater than or equal to the length stops execution in both the Cerune VM and generated programs. Every backend leaves this bounds check visible in its artifact.

An array is copied as one value. Reassigning the original `mut` binding after a copy does not change the earlier copy.

```cerune
mut first: [i64; 2] = [10, 20];
second: [i64; 2] = first;
first = [30, 40];
print(second[0]); // 10
```

An element type may be `bool`, `i8`, `u8`, `i16`, `u16`, `i32`, `u32`, `i64`, `u64`, `f32`, `f64`, `string`, a named product type, a sum type, or another fixed array. A fixed array may also be used as a field of a product type.

```cerune
type Point {
    x: i64,
    y: i64,
}

type Path {
    points: [Point; 4],
}

path: Path = Path {
    points: [
        Point { x: 0, y: 0, },
        Point { x: 1, y: 1, },
        Point { x: 2, y: 4, },
        Point { x: 3, y: 9, },
    ],
};

print(path.points[2].y);
```

Fixed arrays may be nested directly. In `matrix[row][column]`, the two indices are checked in sequence.

```cerune
matrix: [[i64; 3]; 2] = [[1, 2, 3], [4, 5, 6]];
print(matrix[1][2]); // 6
```

Fixed arrays may be used as function parameters and results. They remain values and are copied across the function boundary.

An element of a `mut` array can be updated with `values[index] = value;`. Nested arrays support forms such as `matrix[row][column] = value;`. Indices are evaluated from left to right and each is bounds-checked immediately. The right-hand side is evaluated only after every check succeeds, followed by one write. If a check fails, the right-hand side is not evaluated and the array is unchanged.

Updating one copy of an array does not change another copy. The assigned value must have the declared element type. Updating through an immutable binding is an error, just like reassigning the complete array.

See [Fixed array design](../design/fixed-arrays.en.md) for the detailed design and bounds-check representation in each backend.


### Constants in type lengths

```cerune
const COUNT: u32 = 2;
values: [i64; COUNT] = [7, 9];
same: [i64; 2] = values;
print(array_len(same)); // 2
```

Specify a positive integer literal, an integer constant name, or `alias::COUNT`. Every integer kind is accepted, but the value must be positive and at most `i64::MAX`. Declaration order is unrestricted. Resolved lengths determine type identity; mismatched initializer counts remain errors.

Write calculations in definitions such as `const COUNT: i64 = BASE + 1;`. `[T; COUNT + 1]`, calls in type lengths, and runtime variables are unsupported. Cycles through types are diagnosed. Public types may use local private size constants; importing a constant name requires `pub`.

The shared resource limit is 100,000 scalar units per aggregate value and type-computation depth 128, applying equally to literals, constant names, and `infer`. IR retains the constant's computation and its type-reference locations. See [evaluation and limits](../design/constant-array-lengths.en.md) and the [example](../../examples/constant_array_lengths.ceru).

### Array element count

`array_len(values)` accepts one array and returns its outermost element count as `i64`, regardless of the element type: `N` for `[T; N]`, or the runtime length for `[T]` (dynamic arrays currently support IR/VM/C/LLVM/QBE/WAT/ASM/native objects). Use `byte_len` for string bytes.

```cerune
matrix: [[i64; 3]; 2] = [[1, 2, 3], [4, 5, 6]];
print(array_len(matrix));    // 2
print(array_len(matrix[0])); // 3
```

Evaluate the argument exactly once. A known length does not remove calls in `array_len(make())` or evaluation of array elements. If the argument fails, report the original failing expression without returning a length. Short-circuited operands remain unevaluated; a loop condition evaluates the argument each time the condition is checked.

Constant expressions support this operation, subject to constant-expression rules for the entire argument. Failures in unused constants are still diagnosed, and ordinary function calls remain forbidden. Integer results can be stored in constants and used as array type lengths.

Functions, constants, and import aliases cannot use this name. Variable and function namespaces remain separate. Wrong argument counts/types and discarded call results are diagnosed. See the [aggregation example](../../examples/array_length.ceru) and [evaluation-order example](../../examples/array_length_order.ceru).


### Fixed-array iteration

Dynamic arrays use the same iteration rules in IR/VM/C/LLVM/QBE/WAT/ASM/native objects; zero length skips the body.

```cerune
values: [i64; 3] = [4, 7, 9];
for (value: infer in values) { print(value); }
for (index: i64, mut value: infer in values) {
    value = value + index;
    print(value);
}
print(values[1]); // 7
```

Iteration visits a fixed or dynamic array from the beginning. `in` is reserved. Version 0.13.0 allows either or both bindings to omit `infer`, as in `for (i:, value: in values)` and `for (i: i64, value: in values)`. With v0.12.0, write a type or `infer` after each colon as shown above.

The index is an immutable `i64`. The array determines the element type. For example, `for (v: u8 in [1])` fails because the array contains `i64` values. Write `[1u8]` for a `u8` element.

Evaluate and copy the subject once on entry, in the outer scope. Changes to the original array inside the body do not affect this snapshot. Each element is also copied; `mut` permits changing that iteration's copy only. Bindings are body-local; duplicate declarations in that body and shadowing constants/import aliases are diagnosed.

`continue` advances to the next element; `break`/`return` retain their existing meaning. An immediate `break` still follows complete subject evaluation. Subject/body failures stop at the original failing expression. A `return` inside iteration alone does not establish that the function returns on every path. An empty dynamic array runs the body zero times.

Use `in borrow values` or `in borrow values[start..end]` to read the source array. Indices start at zero within the range. Update the source after the loop. [Runnable example](../../examples/dynamic_arrays/borrowed_range.ceru)

For ordinary iteration, Cerune IR exposes the snapshot, length, and cursor as internal `$for_in_*` bindings and an existing `for`. Subject/body source locations are retained; generated control expressions point to the header. See the [design](../design/array-iteration.en.md) and [aggregation/search example](../../examples/array_iteration.ceru).

### Maps and sets (v0.14.0 development build)

The [inventory example](../../examples/inventory_map.ceru) uses `std:collections::map` to store a total for each warehouse ID and `std:collections::set` to store the IDs alone. Use `get` to look up a value that may be absent and `contains` to check membership.

For [declarations](../../examples/symbol_keys.ceru), `get_by` and `contains_by` can match a name against a key that also includes a line number. The first match wins. When `try_index_by` builds a map keyed by name, repeated names keep their first position and the last declaration. The [map and set rules](../design/collection-map-set.en.md) explain capacity limits and key comparisons.

`try_insert` returns the updated collection in `Ok`. At the key limit an existing key can still be updated. A new key yields `Err` carrying `Full`. `remove` returns the remaining entries in insertion order. The [array checks, copies and storage example](../design/collection-map-set.en.md) shows how to vary the limit and inspect the result.

The [hash tables](../design/collection-hash.en.md) in `std:collections::hash` support repeated lookups. `try_index_by` builds a `HashMap<K, V>` and `try_collect` builds a `HashSet<K>`. A `KeyOps<K>` value supplies hashing and equality. The first occurrence fixes the key’s position. The last matching row supplies the value.

### Using an array as a queue

[`std:collections::fifo`](../../src/standard/collections_fifo.ceru) lets you store values in a fixed or dynamic array and retrieve them in arrival order. This example uses the two elements in `slots[1..3]`.

```cerune
import "std:collections::fifo" as fifo;

fn main() -> void {
    mut slots: [i64; 4] = [99, 0, 0, 99];
    mut q: = fifo::start(borrow slots[1..3]);

    fifo::Push::Ready { index: put, next: added } =
        fifo::plan_push(borrow slots[1..3], q) else { return; };
    slots[1 + put] = 7;
    q = added;

    fifo::Pop::Ready { index: take, next: removed } =
        fifo::plan_pop(borrow slots[1..3], q) else { return; };
    value: = slots[1 + take];
    q = removed;
    print(value); // 7
    print(q.len); // 0
}
```

The `index` in `Ready` counts from zero at the start of the supplied slice. Both `put` and `take` are zero here, so the example writes and reads `slots[1]` in the original array. Pass the same slice and the current `q` on each call. Assign `next` to `q` after the read or write succeeds.

| Function | Result |
| --- | --- |
| `start<T>(borrow slots: [T]) -> Cursor` | `head` (front index) and `len` (item count) start at zero. `capacity` is the length of the supplied slice. All three fields are `i64` |
| `plan_push<T>(borrow slots: [T], c: Cursor) -> Push` | `Push::Ready` gives the slot to write (`index`) and the cursor after insertion (`next`). A full queue gives `Push::Full` |
| `plan_pop<T>(borrow slots: [T], c: Cursor) -> Pop` | `Pop::Ready` gives the oldest item's slot (`index`) and the cursor after removal (`next`). An empty queue gives `Pop::Empty` |

Both operations first check that `capacity` matches the current slice length and `0 ≤ len ≤ capacity`. A positive capacity requires `0 ≤ head < capacity`. A zero capacity requires `head = 0`. A failed check gives `Push::Invalid` or `Pop::Invalid`. For a zero-length slice, `start` sets all three fields to zero. A push then returns `Push::Full` and a pop returns `Pop::Empty`.

### Deque operations

In the development version, [`std:collections::deque`](../../src/standard/collections_deque.ceru) provides type aliases for the [FIFO](#using-an-array-as-a-queue) types `Cursor`, `Push` and `Pop`. The aliases keep the same names. `start(borrow slots)` returns the same initial cursor. Pass the same range and the current cursor to each operation.

| Function | Slot selected by `Ready.index` | Front and count in `Ready.next` |
| --- | --- | --- |
| `plan_push_front(borrow slots, c)` | Write just before the front | Make that slot the front and add one |
| `plan_push_back(borrow slots, c)` | Write just past the back, or at `c.head` if empty | Keep the front and add one |
| `plan_pop_front(borrow slots, c)` | Read the front | Advance the front by one and subtract one |
| `plan_pop_back(borrow slots, c)` | Read the back | Keep the front and subtract one |

Indices wrap in both directions. Each function selects a slot in constant time and leaves the array and cursor intact. An inconsistent range length or cursor yields `Invalid` first. For a valid cursor, adding to a full deque yields `Full` and removing from an empty one yields `Empty`.

As in the [task example](../design/standard-library.en.md#double-ended-queues), the caller reads or writes the slot at `index` and assigns `next` on success. When a task contains a dynamic array, the assignment checks the space needed to copy its payload. Exceeding the limit stops execution at that assignment.

### Bit set operations

The development version of [`std:collections::bitset`](../../src/standard/collections_bitset.ceru) tracks integers from zero up to but excluding `size`. The caller supplies the required number of `u64` words. Start each word at zero for an empty set. Both `size` and the number `bit` have type `i64`. The `Option` type comes from `std:option`.

| Function | Result |
| --- | --- |
| `word_count(size)` | The ceiling of `size / 64` as an `Option<i64>`. Zero gives `Some { value: 0 }` and a negative size gives `None`. |
| `contains(borrow words, size, bit)` | `Some { value: true }` for a member, `Some { value: false }` for an absent number, or `None` for invalid input. |
| `plan_insert(borrow words, size, bit)` | An `Edit` for setting the selected bit to one. |
| `plan_remove(borrow words, size, bit)` | An `Edit` for clearing the selected bit. |

Pass an array or slice of exactly the required length as `words`. The length and number are checked before reading a word. A length mismatch or an out-of-range number gives `Edit::Invalid` for either update.

For `Edit::Ready { index, value, changed }`, `index` is the offset `bit / 64` from the start of the supplied range. The `u64` result `value` sets or clears bit `bit % 64`, counting from the low end. All other bits, including unused bits in the last word, keep their values. Inserting a member again or removing an absent number sets `changed` to `false`.

As in the [visited blocks example](../design/standard-library.en.md#bit-sets), the caller applies the update with `words[index] = value;` when needed. Use the latest words to plan each subsequent change. All four functions use constant time and working space.

### Arenas and typed indices

The development version of [`std:collections::arena`](../../src/standard/collections_arena.ceru) provides `Id<T>` for indexing an array of elements of type `T`. For example, use `Id<Block>` to follow a branch in an array of basic blocks. Passing an `Id<Value>` to the same lookup produces a type error at that argument.

An `Id<T>` is a record with one field, `index: i64`. Each function borrows an array or slice of `T` as `nodes`. Index 0 denotes the first element of the supplied range. The `Option` type comes from `std:option`.

| Operation | Result |
| --- | --- |
| `next_id(borrow nodes)` | An `Id<T>` with the current length as its index. It identifies the next element once an append succeeds. |
| `id_at(borrow nodes, index)` | An `Option<Id<T>>` containing the ID in `Some` when `0 <= index` and `index < array_len(nodes)`, or `None` otherwise. |
| `contains(borrow nodes, id)` | `true` if `id.index` is in range. The check reads only the index and length. |
| `get(borrow nodes, id)` | An `Option<T>` containing the element in `Some` if the index is in range, or `None` otherwise. |

Appending to the same array or increasing capacity with `array_reserve` preserves the indices of existing elements. When `array_try_push` returns `false`, both the length and the next ID stay the same. The [loop example](../design/standard-library.en.md#an-arena-of-basic-blocks) checks that each append succeeds before using the new ID.

An ID records the element type and position. If two arrays have the same element type, the array you supply determines which value you read. Update stored links when sorting or removing an element shifts positions.

Creating and checking IDs takes constant time. `get` calls [`std:collections::get`](../../src/standard/collections.ceru) and returns the element by value. The time and space required to copy it depend on its size, including any nested dynamic arrays.

## Sum types and match

In `n: i64 = decimal(text)?;`, `Ok` binds the value to `n` and `Err` returns immediately from the function. The corresponding variants of `Option` are `Some` and `None`. [Declarations ending in `?` and an example](../design/error-handling.en.md)

Inside a block, `binding-else` selects one variant. For example, in a loop, `num::ParseI64::Value { value: n } = num::parse_i64(text) else { continue; };` makes `n` available to the following statements when parsing succeeds. The prefix `let` is optional. Every path through `else` must exit with `return` or, inside a loop, `break` or `continue`.

Write `=` directly after the pattern. In v0.13.0, close the binding with `};` as in `else { continue; };`. The v0.14.0 development build also accepts `else:` followed by indented statements such as `continue;` on the following lines. Returning to the enclosing indentation ends the binding, with no extra semicolon. [Example and branch trace](../design/error-handling.en.md#sum-numeric-rows-with-binding-else)

| Spelling | Meaning |
| --- | --- |
| `n: = expr;` | Bind a new name and infer its type from the initializer. |
| `E::A { x: n } = expr else { return; };` | On a match, bind field `x` to the new name `n` with the type declared for the field. |
| `n = expr;`, `items[i] = expr;` | Update an existing variable or array element. |

`enum Lookup { Found { text: string }, Missing }` declares a payload variant and an empty variant. Construct them with `Lookup::Found { text: "空" }` and `Lookup::Missing {}`. Types are nominal and can appear in bindings, arguments, returns, arrays, products, and constants.

```cerune
enum Lookup { Found { text: string }, Missing }
value: Lookup = Lookup::Found { text: "空" };
match value {
    Lookup::Found { text: text } => { print(text); },
    Lookup::Missing {} => { print("未登録"); },
}
```

`match` supports statements and expressions. Evaluate and copy the subject once, then try arms in source order. An optional `if condition` after a pattern evaluates its `bool` condition only for a matching tag; false continues to the next arm. Every variant requires an unguarded arm, after which another arm for that variant is unreachable. Evaluate only the selected body/result. Use `field: name` for a whole field, `field: (a, b)` for its tuple elements or `_` for any unused value. Each name is immutable and local to the arm. Parenthesize constructors used directly as subjects. Constructor fields evaluate in source order; reassigning a copy does not alter other values.

`enum` and `match` are keywords. `pub enum` exports all variants and fields; importers use `alias::Enum::Variant`. Enum payload defaults, recursive value types, direct field access, product updates, whole-arm wildcards, and nested patterns are unsupported. Whole-enum display/equality follow the [aggregate rules](../design/aggregate-values.en.md). Return, break, and continue retain their ordinary function/loop targets. Match does not catch runtime stops. See the [design and representation](../design/sum-types.en.md) and [example](../../examples/sum_lookup.ceru).

Statement arms use `=> { statements... }`; expression arms use `=> expression`. All result types agree. An expected type applies to every arm; otherwise the first result establishes the type. No implicit conversions or block expressions are added. Pattern bindings are scoped to their guard and arm.

```cerune
label: string = match value {
    Lookup::Found { text: text } if byte_len(text) > 0 => text,
    Lookup::Found { text: _ } => "空欄",
    Lookup::Missing {} => "未登録",
};
```

## Compile-time constants

`const LIMIT: u64 = 64 * 2;` evaluates a typed expression during compilation. Declarations belong at file scope and can be used in functions and field defaults. Forward references are allowed; cycles and dependency depths beyond 128 are diagnosed.

Constants can hold numbers, booleans, strings, fixed arrays, tuples, structs and enum values. Both `match` and `if` expressions evaluate only the selected result. `&&` and `||` short-circuit. References to runtime variables and calls to ordinary functions are errors even in skipped expressions. The compiler checks and evaluates every constant, including unused ones, and reports the location of a failing expression.

Declare constants at file scope. Each declaration fixes the value, and local bindings must use other names. Use `pub const` to export a constant and `alias::LIMIT` to read it in another file. Integer constants can also specify array lengths. See [how the compiler evaluates constants](../design/constants.en.md) and the [example](../../examples/constants.ceru).

### Calling a function in a constant initializer

```cerune
const fn blocks(n: i64) -> i64 {
    return n / 4 + if n % 4 == 0 { 0 } else { 1 };
}
const COUNT: i64 = blocks(9);
data: [i64; COUNT] = [10, 20, 30];
print(blocks(9) == COUNT);
```

When a constant initializer calls a `const fn`, the compiler evaluates arguments from left to right and computes the return value. Here `COUNT` becomes 3, so the array holds three elements. The last line calls the same function at runtime and prints `true`. Use `pub const fn` to export a function.

The argument to `blocks` can also be [an integer selected by matching an enum value](../design/owned-routes.en.md#pass-the-selected-integer-to-a-constant-function).

Use integers, floating-point numbers, `bool` and `string` for parameters, results and local variables. You can combine these types in fixed arrays, records declared with `type` and enums declared with `enum`. The body can use arithmetic, local assignments, branches, loops and calls to other `const fn` functions. The compiler checks all branches for I/O, external calls and cycles through constants or functions.

The following example uses `concat` to join the station name and the measurement for each of two packet labels.

```cerune
const fn packet_label(kind: string) -> string {
    return concat("東京\0", kind);
}
const LABELS: [string; 2] = [packet_label("気温"), packet_label("風")];
print(byte_len(LABELS[1])); // 10
print(LABELS[1] == "東京\0風"); // true
```

`byte_len` counts six bytes for `東京`, one for NUL and three for `風`. The `==` and `!=` operators compare all bytes, including those after NUL. In the [full example](../../experiments/images/packet_labels.ceru), a constant function takes a `[string; 2]` array, updates a copy and returns it.

In the [temperature example](../../experiments/images/packet_record.ceru), `const fn next_packet(previous: Packet, temperature: i64) -> Packet` takes the previous packet and a new temperature. It reads the array in `previous.readings` and returns a new `Packet` with the two latest readings.

In the [packet reception example](../../experiments/images/packet_status.ceru), after five of eight bytes arrive, `packet_status(5)` returns `PacketStatus::Need { bytes: 3 }`. The function `missing_bytes` takes this enum value and retrieves 3 with the `match` arm `PacketStatus::Need { bytes: n } => n`. The binding `n` is available in that arm's guard and result expression.

Every field of a record or any enum variant must have a type supported as a `const fn` parameter. Use an ordinary `fn` for operations on tuples and dynamic arrays.

An initializer that calls a `const fn` can execute up to 100,000 instructions per constant, including its callees. Each value can contain up to 100,000 record fields, enum fields and fixed array elements in total, including nested values. The initializer can also construct or copy up to 100,000 fields in total across constant functions and their helpers. Enum values count the tag and the fields of every variant. Even `PacketStatus::Complete {}` counts as two fields, the tag and the unused `bytes` field initialized to zero.

The total bytes produced by `concat` in constant functions and the total string bytes in the final value each have a 64 MiB limit. Use `emit-ir` to inspect the computed value and instruction count. See the [packet size example](../../examples/packet_sizes.ceru) and [how the compiler counts instructions, fields and bytes](../design/constants.en.md#how-much-work-can-one-initializer-perform).

### Standard module constants

For example, a scheduling app can express a session of one hour and thirty minutes as 90 minutes.

```cerune
import "std:time::units" as units;

const SESSION_MINUTES: i64 = units::MINUTES_PER_HOUR + 30;
print(SESSION_MINUTES);
```

Single files and projects use the same `pub const` declarations. The compiler evaluates these constants independently of the target OS and CPU. Reading them requires no clock or external host connection.

| Import | Public names | Types and values |
| --- | --- | --- |
| `std:num::limits` | Append `MIN`, `MAX`, `BITS` to `I8_`, `U8_`, `I16_`, `U16_`, `I32_`, `U32_`, `I64_`, `U64_` | For n bits, signed values range from −2ⁿ⁻¹ to 2ⁿ⁻¹−1 and unsigned values from 0 to 2ⁿ−1. Limits have the corresponding integer type. Widths use `i64`. For example, `U8_MAX` is `255u8` and `U8_BITS` is `8i64` |
| `std:num::float::limits` | Append `BITS`, `MANTISSA_DIGITS` to `F32_`, `F64_` | Both use `i64`. Widths are 32 and 64 bits respectively. Precision including the implicit leading 1 is 24 and 53 bits |
| `std:num::float::limits` | Append `MIN`, `MAX`, `MIN_POSITIVE`, `MIN_SUBNORMAL`, `EPSILON`, `INFINITY`, `NEG_INFINITY`, `NAN` to `F32_`, `F64_` | In `f32` or `f64`, the most negative and most positive finite numbers, smallest positive normal and subnormal numbers, gap from 1 to its successor, positive and negative infinity, and NaN |
| `std:math::constants` | Append `PI`, `TAU`, `E`, `SQRT_2` to `F32_`, `F64_` | π, 2π, Euler's number and √2. Each decimal literal rounds to its declared `f32` or `f64` type |
| `std:time::units` | `SECONDS_PER_MINUTE`, `MINUTES_PER_HOUR`, `SECONDS_PER_HOUR`, `MILLISECONDS_PER_MINUTE` | `i64` values 60, 60, 3,600 and 60,000 respectively |
| `std:time::units` | `MILLISECONDS_PER_SECOND`, `MICROSECONDS_PER_SECOND`, `NANOSECONDS_PER_SECOND` | `i64` values 1,000, 1,000,000 and 1,000,000,000 respectively |
| `std:time::units` | `MICROSECONDS_PER_MILLISECOND`, `NANOSECONDS_PER_MICROSECOND`, `NANOSECONDS_PER_MILLISECOND` | `i64` values 1,000, 1,000 and 1,000,000 respectively |
| `std:bytes::units` | `BITS_PER_BYTE`, `BYTES_PER_KIB`, `BYTES_PER_MIB`, `BYTES_PER_GIB` | `i64` values 8, 2¹⁰, 2²⁰ and 2³⁰ respectively |
| `std:ascii` | `NUL`, `TAB`, `LF`, `CR`, `SPACE`, `ZERO`, `NINE`, `MINUS` | `u8` values 0, 9, 10, 13, 32, 48, 57 and 45 respectively. For example, `ZERO` is the byte for the character `0` |

`F32_EPSILON` is 2⁻²³ and `F64_EPSILON` is 2⁻⁵². Use `x != x` to test for NaN. Its payload is unspecified.

Time conversions use `i64` to support signed differences. For a `u64` difference between two `monotonic_ns()` readings, use `elapsed / u64(units::NANOSECONDS_PER_MILLISECOND)` to get milliseconds. The application chooses its calendar and time zone rules.

Saving an [IR or VM image](../design/owned-routes.en.md) checks every imported constant declaration. You can save both integer and floating-point constants. The [second hand example](../../examples/standard_constants.ceru) uses the bit width from `std:num::float::limits` and π from `std:math::constants`. Replaying the image prints `30`, `half turn` and `480` in that order.

## Modules and visibility

```cerune
import "values.ceru" as values;
item: values::Reading = values::reading(7);
print(item.amount);
```

Use external types, functions, and constants through `alias::name`. Imports precede definitions and statements. Definitions are private to their file unless marked `pub fn`, `pub type`, `pub enum`, or `pub const`. Public types expose all fields; public parameter/result types and fields cannot contain private types.

Imported files allow only imports, types, functions, and constants at top level. Loading executes no initialization and never invokes a dependency's `main`. Relative `.ceru` paths resolve against the declaring file's directory, using `/` separators. Cycles, private access, duplicate aliases, and alias collisions with definitions or bindings are diagnosed. `import`, `as`, `pub`, and `const` are keywords.

A `pub import "readings.ceru" as readings;` declaration lets callers use the alias to reach public definitions such as `api::readings::state`. Wildcards, imported variables, and mutable module state are unsupported. See the [rules and loading limits](../design/modules.en.md) and [executable examples](../../examples/modules/README.en.md).

### Line input through a virtual standard module

Explicitly import the bundled module with `import "std:io" as io;` and call `io::read_line(max_bytes)`. The result is the ordinary enum `io::ReadLine::Line { text: string }` / `io::ReadLine::End {}`. Preserve LF/CRLF and distinguish blank lines from EOF. Limits range from 1 to 2147483647 bytes including line endings. Read, UTF-8, limit, budget, and other errors diagnose and stop execution.

Currently available through HIR/MIR/SSA/VM Rust input connection APIs. [CLI and generated C/LLVM/QBE/Native stdin](../design/stdin-connections.en.md) are also available. [Versioned WAT input hosts](../design/wat-input-host.en.md) are also implemented. **Windows console input remains unsupported.** Standard modules are not searched through files or environment variables; emit-sources exposes their text, types can be inspected in IR, and source origins remain observable. See [resolution and execution examples](../design/standard-modules.en.md) and the [consumption/failure contract](../design/line-input.en.md).

### Read a decimal floating-point number

Import `std:num::float` and call `parse_f32(text)` or `parse_f64(text)`. An optional sign, decimal point and exponent are accepted. Rounding uses the nearest value of the requested type, with ties going to the even significand. The result is `Value`, `InvalidFormat` or `OutOfRange`. [Syntax and examples](../design/float-parsing.en.md)

`parse_f32_in(text, start, end)` and `parse_f64_in(text, start, end)` convert part of a string to a floating-point number. Both offsets are `i64` byte positions from the start of the string. The same syntax and rounding rules apply to the range `[start, end)`. Empty, reversed or out-of-bounds ranges and offsets inside a UTF-8 character produce `InvalidFormat`.

### Explicit integer parsing

`num::parse_u64(text)` returns `num::ParseU64`. The largest `Value { value: u64 }` is 18446744073709551615. `-0` yields zero, negative nonzero values yield `OutOfRange {}`, and malformed suffixes yield `InvalidFormat {}`.

Use `parse_i8`, `parse_u8`, `parse_i16`, `parse_u16`, `parse_i32` and `parse_u32` for 8-, 16- and 32-bit integers. For example, `parse_u8("255")` returns `Value { value: 255u8 }` and `parse_u8("256")` returns `OutOfRange {}`.

Import `"std:num" as num` and call `num::parse_i64(text: string) -> num::ParseI64`. Results are `Value { value: i64 }`, `InvalidFormat {}` and `OutOfRange {}`. Validate the complete ASCII grammar `-?[0-9]+` before checking the i64 range. Leading zeros are allowed and `-0` is zero. `+`, whitespace, line endings, NUL and non-ASCII digits are rejected without mutation or normalization.

`import "std:num::range" as field;` provides `field::parse_i64(text, start, end)` and `field::parse_u64(text, start, end)`. Both read UTF-8 bytes from `start` up to but excluding `end`. Empty fields and invalid ranges return `InvalidFormat`.

All existing routes support it. Bundled Cerune source implements the checks and keeps their generation observable. See the [contract](../design/integer-parsing.en.md) and [basic example](../../examples/integer_parsing/README.en.md).

### Format an integer as a string

Use `std:num::format` to get a `string` representation of an integer. Choose a function by the integer type and the base you want to display.

| Function | Notation | Argument | Return value |
| --- | --- | --- | --- |
| `decimal_i64(value: i64) -> string` | Signed decimal | `-64` | `"-64"` |
| `decimal_u64(value: u64) -> string` | Unsigned decimal | `6896u64` | `"6896"` |
| `hex_u64(value: u64) -> string` | Lowercase hexadecimal | `6896u64` | `"1af0"` |

All three functions use only the digits needed and return `"0"` for zero. `decimal_i64` adds `-` only for negative values. To display `0x1af0`, use `concat` to prepend `"0x"`.

```cerune
import "std:num::format" as fmt;

offset: u64 = 6896;
print(concat("0x", fmt::hex_u64(offset)));
```

The [code size report](../../examples/integer_format.ceru) prints the code offset within an executable in hexadecimal. On the same line, it shows the byte count and the change since the previous build in decimal.

To add leading zeros, pass a minimum digit count as the second argument to one of the following functions. The count covers digits only. All three take `min_digits: i64` from 0 through 20 and return `Option<string>`.

| Function | Example call | Return value |
| --- | --- | --- |
| `decimal_i64_padded(value: i64, min_digits: i64)` | `fmt::decimal_i64_padded(-3, 3)` | `Some{value: "-003"}` |
| `decimal_u64_padded(value: u64, min_digits: i64)` | `fmt::decimal_u64_padded(7u64, 4)` | `Some{value: "0007"}` |
| `hex_u64_padded(value: u64, min_digits: i64)` | `fmt::hex_u64_padded(10u64, 2)` | `Some{value: "0a"}` |

A count of 0 uses just the digits needed. Longer values retain all their digits, so `fmt::hex_u64_padded(6896u64, 2)` returns `Some{value: "1af0"}`. Counts below 0 or above 20 return `None`. The [packet log](../../examples/packet_log.ceru) uses `?` to extract each string and pass `None` back to its caller if any count is out of range.

### String byte access and strict UTF-8 decoding

Import `"std:string" as str` to inspect UTF-8 bytes and decode validated byte arrays into strings. Byte reads are provided by `str::byte_at(text: string, index: i64) -> u8` and `str::byte_at_i64(text: string, index: i64) -> i64`, both of which stop via the runtime check on out-of-range indices. Use `str::try_byte_at(text: string, index: i64) -> str::ByteAt` (`Byte { value: u8 }` / `OutOfBounds {}`) to handle out-of-range indices as values, and `str::to_bytes(text: string) -> [u8]` to copy all UTF-8 bytes into a dynamic array.

Use [UTF-8 byte conversion](../design/strings.en.md) in `std:string`.

| Operation | Whole dynamic array | Range of a fixed or dynamic array | Result |
| --- | --- | --- | --- |
| Validate | `str::validate_utf8_offset(bytes)` | `str::validate_utf8_slice(borrow bytes[i..j])` | An `i64` equal to `-1` on success or the start of the first invalid sequence |
| Decode | `str::try_from_utf8(bytes)` | `str::try_from_utf8_slice(borrow bytes[i..j])` | `str::FromUtf8` with `Ok { text: string }` or `Invalid { offset: i64 }` |
| Stop on invalid input | `str::from_utf8(bytes)` | — | `string` |

Offsets count bytes from zero at the start of the supplied range. Empty input is valid. The RFC 3629 checks reject overlong encodings, UTF-16 surrogates, code points above `U+10FFFF`, truncated sequences and stray continuation bytes. Embedded NUL is preserved. Exceeding the string heap limit stops execution at the conversion.

### Program arguments

Import `std:env` explicitly to use `env::arg_count() -> i64` and `env::arg(index: i64) -> env::Argument`. Results are `Value { text: string }` / `Missing {}`. Empty text is Value, nonnegative out-of-range indices are Missing, and negative indices stop with source diagnostics. Contents are neither normalized nor split again.

HIR/MIR/SSA/VM, CLI and generated C/LLVM/QBE/WAT are supported. Values after the first CLI `--` are program arguments, excluding executable/source names. Defaults are 4096 entries and 1048576 total UTF-8 bytes; override with `--argument-count-limit` / `--argument-byte-limit` before the delimiter. Invalid Unicode, NUL and limit excess stop startup preparation. Returned strings separately obey the string-heap limit.

Existing embedding APIs never read OS arguments implicitly and report unconfigured access. Inject arguments using `run_with_arguments` or related APIs. See the [contract](../design/dogfooding-inputs.en.md) and [example](../../examples/arguments/README.en.md).

### File reads and new-file creation

Import `"std:fs" as fs` to use `fs::read_text(name, max_bytes) -> string` and `fs::write_new(name, text, max_bytes) -> void`. Whole-file UTF-8 limits range from 0 to 2147483647 bytes. Existing files are never overwritten. Preserve NUL, CR/LF, and combining characters, and stop with source diagnostics on errors.

For binary files, `import "std:fs::bytes" as fs;` provides `fs::read_bytes(name, max_bytes) -> [u8]` and `fs::write_bytes_new(name, bytes, max_bytes) -> void`. HIR, MIR, SSA, VM, generated C on Windows/Linux, the x86-64 LLVM, QBE and Native routes on Windows/Linux, and WAT with a file host can read and save every byte of an object file. [ELF header example](../../examples/files/README.en.md)

**HIR/MIR/SSA/VM support explicit Rust API connections and Windows/Linux CLI `--file-root <directory>`. Generated C/LLVM/QBE/Native also support Windows/Linux. WAT supports versioned host connections; a Windows/Linux [real-OS reference host](../../experiments/wat_host/README.en.md) is also available.** Unconfigured access stops with `unconfigured`. See the [contract and connection APIs](../design/file-io.en.md) and [example](../../examples/files/README.en.md).

## Functions and entrypoint

`fn` defines a named computation. Every parameter and the return type are explicit.

```cerune
fn add(left: i64, right: i64) -> i64 {
    return left + right;
}

answer: i64 = add(20, 22);
```

In a block, use `return expression;` on every path that returns a value. The compiler checks that each path through the function returns a value. A trailing expression by itself does not return it.

In the v0.14.0 development build, a named function that returns a value can use `=> expression;` in place of a block containing one `return`. For example, `fn add(left: i64, right: i64) -> i64 => left + right;` evaluates the sum once per call. This form also works with `const fn`. Anonymous functions use braces.

A function without a value uses `-> void`. It may reach the end of its block or exit early with `return;`. A value-returning call is used as an expression, while a `void` call is a statement.

```cerune
fn show(value: i64) -> void {
    print(value);
}

show(answer);
```

Function names are resolved across the whole file, so a call may precede its definition. Parameters and local bindings are not visible outside their function. A function also cannot read a top-level runtime binding.

Top-level executable statements receive a compiler-generated entrypoint. A program may instead define `fn main() -> void`, but an explicit `main` cannot be combined with top-level executable statements. `main` takes no parameters.

Parameters and results accept numbers, `bool`, `string`, user-defined types, fixed and dynamic arrays, and function values. Updating an array passed by value preserves the caller's copy. The language sets no fixed parameter count limit.

Functions can call themselves or recurse through other functions. CLI call depth defaults to 128 and accepts limits from 1 to 128. A function with large local values can exhaust physical stack space before reaching that limit.

Cerune IR and bytecode expose function IDs, parameter binding IDs, calls, and returns. Backend artifacts expose how those entities become function symbols, arguments, local storage, and ABI registers or memory. See [Function design](../design/functions.en.md) for details.

### Write the first argument before the function

Read `x.shift(2)` as `shift(x, 2)`. Both lines below print `10`.

```cerune
fn shift(x: i64, dx: i64) -> i64:
    return x + dx;

print(shift(shift(5, 2), 3));
print(5.shift(2).shift(3));
```

Cerune evaluates `x` once, passes it as the first argument and evaluates the remaining arguments from left to right. If evaluation stops, earlier output and the location of the failing expression remain available. Function names resolve as in ordinary calls.

| Spelling | Meaning |
| --- | --- |
| `item.count` | Read the field named `count` |
| `item.count()` | Call `count(item)` |
| `name.text::scalar_count()` | Call `text::scalar_count(name)` after `import "std:string" as text;` |
| `n.echo::<i64>()` | Supply a type argument to `echo::<i64>(n)` |

Write `head(borrow values)` to borrow a range. Use `invoke(item.action, n)` to call a function stored in a field. At the start of a statement, put a value-producing `if` or `match` in parentheses, as in `(if ok { 1 } else { 0 }).show();`.

[Move a point](../../examples/point_path.ceru) compares a chain of calls with nested function calls. In Rust, `parser::SourceSyntax.receiver_calls` locates each complete call, its first argument and the function name.

### Passing functions as values

Use `fn even` to save the function that checks for even numbers. Its type is `fn(i64) -> bool`.

```cerune
fn even(n: i64) -> bool {
    return n % 2 == 0;
}

keep: fn(i64) -> bool = fn even;
print(invoke(keep, 8));
```

In [count_matching.ceru](../../examples/count_matching.ceru), `choose` returns the predicate that `count` applies to each element of the same array.

```text
[-4, -2, 0, 1, 2]
    ├── choose(false) → fn even     → -4, -2, 0, 2 → 4 matches
    └── choose(true)  → fn positive →         1, 2 → 2 matches
```

- `invoke(f, a, b)` evaluates `f`, `a`, then `b` once each and calls only the selected function. An existing function named `invoke` in the module takes precedence.
- Parameters and results can be numbers, `bool` or `string`. You can also pass tuples, records and enums by value. Zero parameters and `void` results are valid. You can copy a function value, store it in an array or assign another function with the same signature to a `mut` variable.
- The v0.14.0 development compiler accepts [function values with explicit types and lengths](../design/generic-functions.en.md#function-values-with-explicit-types-and-lengths), such as `fn column::<u8, 4>`. Write all the arguments at the reference. For example, `fn column` alone leaves the column count open.
- The v0.14.0 development compiler lets named functions and closures mix loans and values. For `fn(borrow Batch, i64) -> i64`, call `invoke(f, borrow batch, 2)` to grant read access to `batch` for the duration of the call. For `fn(borrow [i64]) -> i64`, pass a range with `invoke(f, borrow weights[1..3])`. Passing by value or by loan is part of the signature.
- `fn(borrow [[i64; 2]]) -> i64` reads a range of rows with two integers in each row. A constant equal to `2` gives the same type. Use `fn(borrow [[i64]]) -> i64` for dynamic rows that can vary in length. To borrow an array of function values, call the receiving function directly by name.
- In v0.13.0, function values take arguments by value. To call an external function, wrap it in a Cerune function and pass the wrapper. `main` is the program entry point.
- `invoke(f, (7, true))` passes `7` as a `u8` when `f` has type `fn((u8, bool)) -> bool`. Records and enums must match the declared type and its type arguments. Values containing arrays follow the copy rules of ordinary function calls.
- Use the public path to refer to another module's function, as in `fn filters::even`.

#### Sort indices while keeping the input in place

The development [parcel example](../design/collection-transform.en.md) passes one predicate to `filter`, `any` and `all`. `any` stops at the first `true` and `all` at the first `false`.

In the development build, `equal_range_by` locates a range of matching names in records already sorted by name. Supply a function that [compares a record with a search key](../design/ordered-lookup.en.md).

`stable_indices_by<T>(borrow items: [T], less: fn(T, T) -> bool) -> [i64]` in `std:collections::sort` returns the indices in the order in which to read the elements. Pass a function that returns `true` only when its first argument comes before its second. If both argument orders give `false`, the elements retain their input order. This is a stable sort. Use a consistent ordering. For example, comparing identical names always gives `false`, and if `a` precedes `b` and `b` precedes `c`, then `a` precedes `c`.

```cerune
import "std:collections::sort" as sort;
import "std:string::order" as order;

names: [string; 4] = ["skip", "size", "add", "add"];
indices: [i64] = sort::stable_indices_by(borrow names[1..4], fn order::less);
print(indices);               // [1, 2, 0]
print(names[1 + indices[0]]); // add
```

Indices start at `0` in the borrowed slice. The two occurrences of `"add"` in `names[1..4]` appear at indices `1` and `2`, in that order. Add the slice start, `1`, to get indices `2` and `3` in the original array. An empty slice gives `[]` and a single element gives `[0]`.

The current implementation merges adjacent runs from left to right at widths 1, 2, 4 and so on. While both runs have elements left, it compares their first remaining elements with `invoke(less, right, left)`. It takes the right element first only for `true`, so ties go to the left.

In the [symbol name and line number example](../../examples/symbol_order.ceru), `by_name` compares the `name` fields of two records. The two entries for `"add"` appear in line order, 7 then 12.

#### Keep a threshold with a predicate

In [thresholds.ceru](../../examples/thresholds.ceru) two predicates check the same readings against different limits.

```cerune
fn above(limit: i64) -> fn(i64) -> bool {
    return fn [limit: i64](value: i64) -> bool {
        return value > limit;
    };
}
```

```text
Create                     Call                   Test
above(18) → cool           invoke(cool, 20)       20 > 18 → true
above(22) → warm           invoke(warm, 20)       20 > 22 → false
```

A closure is an anonymous function that can save the values listed in `[]` when created. Here it saves `limit` and receives `value` on each call. The limit remains available after `above` returns and retains its original value across reassignment.

- List each capture with its type, as in `[a: i64, b: bool]`. Numbers, `bool` and `string` are supported. Captures are read-only inside the function. Use an empty list for a function with no captures, such as `fn [](n: i64) -> bool { return n > 0; }`.
- Run `cerune emit-ir examples/thresholds.ceru` and look for `$closure_0` and `$capture_0`. Both predicates share one body. Each function value carries its own threshold, passed as the first argument to the body. Generated names are numbered within each module.
- Run `cerune run examples/thresholds.ceru --trace calls.jsonl`. The program prints `4` and `2`. Checking five readings twice calls the closure ten times. Each call points to `invoke` and the definition spans the text from `fn` to the closing brace.

#### Following a call

In `cerune emit-ir examples/count_matching.ceru`, look for `lower function-dispatch` and the source ID and byte range of `invoke(keep, value)`. Each function value carries a tag identifying a target of its type. The compiler emits a tag check at each call site so every route uses ordinary branches and direct calls.

With `count` at depth 1, the selected `even` or `positive` runs at depth 2. A limit of `--call-depth-limit 1` stops at `invoke`. If the selected function starts and fails, the diagnostic identifies the failing expression inside it.

Each signature needs 1–16 targets, counting named functions and closure bodies together. Creating the same closure with different values counts once. To bound generated code size, add the parameter count, capture count and one per target at each `invoke` site. The total for the program can reach 65,536.

### Functions with type and length arguments

```cerune
fn first<T, const N: i64>(values: [T; N]) -> T { return values[0]; }
print(first::<string, 2>(["日本語", "予備"]));
```

`T` is a type parameter and `const N: i64` is a positive length parameter. In `first(["日本語", "予備"])`, the elements give `T = string` and their count gives `N = 2`. Field access can also supply the declared type and array length. When the values leave a parameter unresolved, supply every argument in declaration order using `::<...>`. Types are existing concrete types; lengths are positive integer literals, integer constant names, or enclosing length parameters. A length parameter is also an i64 body value. Convert to a type parameter with `convert<T>(value)`. `pub fn` and `alias::first::<string, COUNT>(values)` are supported.

Given `(1u8, true)` and `(2, false)` for two parameters of the same type `T`, Cerune matches corresponding elements to infer `T = (u8, bool)`. A function value of type `fn(u8) -> bool` passed to `fn(T) -> U` supplies both `T = u8` and `U = bool`. For closures, only parameters supplied at invocation count towards the signature.

A type parameter on a function, record or enum can specify `T: Integer` (eight integer types), `T: Float` (`f32` and `f64`), or `T: Number` (all ten). The same compile-time check applies to explicit and inferred types. See the [numeric constraints example](../../examples/generic_constraints.ceru).

The v0.14.0 development compiler adds `T: Record` for named record types. Use `borrow row: T` to read the record and `fn(borrow T) -> i64` to pass a function that reads it. The [parcel manifest](../design/generic-functions.en.md#borrowed-records-and-required-operations) declares the required operations as record fields.

Equal resolved types/lengths share one ordinary function instance. Bodies are checked for each used concrete type; unused templates do not guarantee complete body type checking. Calls skipped by short-circuiting are still checked. Value-argument order, copying, and failure rules remain those of ordinary functions. Recursive calls reuse the same specialization. Enum declarations can also take explicit type arguments. See [generic enums](../design/sum-types.en.md#generic-enums). For `type Pair<T> { first: T, second: T }`, construct a value with `Pair::<string> { first: "空", second: "海" }`. See [pairs of arrays and copies](../../examples/generic_pairs.ceru). Compare [inferred and explicit calls](../../examples/generic_inference.ceru) to the same instance. See the [design](../design/generic-functions.en.md) for limits and observation formats and [generic_functions.ceru](../../examples/generic_functions.ceru) for a runnable example.

### Declaring a C function

```ceru
extern "C" fn hypot(x: f64, y: f64) -> f64;
print(hypot(3.0f64, 4.0f64));
```

A declaration takes up to 64 fixed parameters. Use signed or unsigned 8-, 16-, 32- or 64-bit integers, `f32` or `f64`. Results can also be `void`. Choose a name other than `main` and specify concrete types in the declaration.

Each call checks the [registered signature](../design/c-ffi.en.md). Use `call` in `std:ffi` to choose a name at runtime or [`call_bytes`](../design/c-ffi-bytes.en.md) to transfer bytes.

#### Group C declarations by registration prefix

```ceru
extern "C" from "kernel32" {
    fn GetCurrentProcessId() -> u32;
}
print(GetCurrentProcessId());
```

With `from "kernel32"`, the runtime looks up `kernel32::GetCurrentProcessId`. Use the usual function name at the call site. The [OS examples](../../examples/ffi/README.en.md) show how the operator maps a registration to a library and symbol.

- Start the quoted prefix with an ASCII letter or `_`. Continue with ASCII letters, digits or `_`. The full name including `::` and the function name can occupy up to 256 bytes.
- Declare at least one function inside the braces. Mark each exported function with `pub fn`.
- Each function belongs to the enclosing module. To use two functions with the same name, declare them in different modules and call them through import aliases.

## Mutable bindings and reassignment

A binding that needs to change is declared with `mut` before its name:

```cerune
mut count: i64 = 40;
count = count + 2;
print(count);
```

`mut` is not a type. It specifies that the name `count` may be reassigned. For arrays, it also permits element updates through that binding. Reassignment does not contain `: type_spec`; this distinction separates a new declaration from assignment to an existing binding.

Reassigning a binding without `mut` is a type-checking error:

```cerune
count: i64 = 40;
count = 42; // error
```

The assigned value must have the type resolved when the binding was declared. With `infer`, inference happens only at the declaration:

```cerune
mut value: infer = 1; // resolved as i64
value = 2;            // OK
value = 0.5;          // error
```

Cerune IR preserves initialization and reassignment as different statements. Bytecode likewise distinguishes initialization `store` from reassignment `assign`.

## Conditionals, loops, and block scope

In the v0.14.0 development build, named functions (including `const fn`), branches of an `if` statement, `while` and `for` loops, and the `else` clause of a `binding-else` can use a trailing colon and indentation. Indent the first statement further than the header and align the remaining statements with it using spaces. Keep semicolons on statements such as `return;` and `continue;` inside the body. Blank lines and comment-only lines do not set the indentation. In the grammar, `INDENT` marks the first indented statement and `DEDENT` marks the return to the enclosing level.

Use `{}` for an empty body and braces for closure bodies, value-producing `if` expressions and `match` arms. See [the bus example](../../examples/formatting/blocks.ceru) and [how to change the spelling](cli.en.md#source-formatting).

**To choose which statements to run**, use an `if` statement. The condition must be `bool`. The final `else` is optional. An `else if` chain checks conditions in order and executes the first matching branch. Each `else if` counts toward the nesting limit just like an `if` inside an `else` block.

```cerune
if value < 10 {
    print(value);
} else {
    print(10);
}
```

```cerune
if value < 0 {
    print("negative");
} else if value == 0 {
    print("zero");
} else {
    print("positive");
}
```

**To choose a value**, use an `if` expression. Write one expression inside each pair of braces and include a final `else`. Place the semicolon at the end of the declaration.

```cerune
amount: = 17;
capacity: = 0;
boxes: = if capacity > 0 { amount / capacity } else { 0 };
print(boxes);
```

Cerune evaluates the condition once and runs only the selected expression. This example prints `0`. An `else if` chain stops testing conditions at the first true one. In `if a { 1 } else if b { 2 } else { 3 } + 10`, the addition applies to the selected value.

The compiler checks every condition for `bool` and every branch for the same result type. When an assignment, parameter or other context supplies an expected type, Cerune checks each branch against that type. Otherwise the first branch supplies the expected type for the rest. For example, `if a { 1u8 } else { 2 }` yields a `u8`. Writing `2i64` instead produces a type error at that literal.

An `if` expression supplies a value where it appears. A trailing [`?`](../design/error-handling.en.md) in a declaration returns an `Err` from a `Result` or a `None` from an `Option` to the caller.

Run `cerune emit-ir examples/value_selection.ceru` on the [quotient and remainder example](../../examples/value_selection.ceru). The `lower if-value` annotation identifies the source file and byte range of the original `if` expression. Each `Branch` in the [execution trace](../design/observability.en.md) gives the location and outcome of a condition that ran. If the selected expression stops, you can inspect the failing operation’s location and the output produced up to that point.

`while` repeats its body while its condition is `true`. The condition is evaluated before the body on every iteration, so a condition that starts as `false` executes the body zero times.

```cerune
mut count: i64 = 0;

while count < 3 {
    print(count);
    count = count + 1;
}
```

The condition of a `while` must also be `bool`. A `while` is a statement and does not produce a value.

`for` groups a start statement, a `bool` continuation condition, an update statement, and a body. The start statement may declare a new binding or assign to an existing `mut` binding:

```cerune
mut sum: i64 = 0;

for (mut i: i64 = 0; i < 6; i = i + 1) {
    sum = sum + i;
}
```

The start statement runs once. Before every iteration, the continuation condition is evaluated. After every completed iteration, the update statement runs and control returns to the condition. All three header parts are required in the current syntax.

A binding declared by the start statement is visible in the condition, update, and body, but not after the `for`. When the start statement assigns to an existing binding, that binding remains visible after the `for`. The body creates a nested block scope.

`break;` exits the innermost loop. In a `while`, `continue;` proceeds directly to its condition. In a `for`, it proceeds to the update and then the condition. Neither may be used outside a loop.

```cerune
while value < 10 {
    value = value + 1;

    if value < 3 {
        continue;
    }

    if value > 5 {
        break;
    }
}
```

Cerune currently has no labeled `break` or `continue` for naming an outer loop.

Each braced block creates a new scope. Bindings declared inside a block are not visible outside it. An inner block can read an outer binding and can reassign it when it is `mut`.

An inner block may declare a distinct binding with the same name as an outer binding.

```cerune
mut value: i64 = 1;

if true {
    value = 2;          // updates the outer value
    value: bool = true; // a distinct value local to this block
    print(value);       // the bool value
}

print(value);           // the i64 value
```

Cerune IR assigns deterministic IDs to bindings so references remain unambiguous when names are reused. Structured `if`, `while`, `for`, `break`, and `continue` statements remain visible in Cerune IR. A `for` keeps its initializer, condition, body, and update as distinct parts. During lowering into Bytecode and backend IRs, structured loops become condition, body, update when applicable, and exit paths. `break` and `continue` become jumps to the correct path of their target loop.

### Calling a function on block exit

When execution reaches `defer show(n);`, Cerune evaluates each argument once, from left to right, and saves its value. On block exit, Cerune runs each registered call once, most recent first.

```cerune
fn show(n: i64) -> void {
    print(n);
}

fn count() -> i64 {
    mut n: i64 = 1;
    defer show(n);
    n = 2;
    defer show(n);
    return n + 1;
}

print(count());
```

The first call saves `1` and the second saves `2`. The `return` statement first evaluates `n + 1` to obtain the return value `3`. Then `show(2)` and `show(1)` run. Finally, the caller prints `3`.

- When a block ends or a function returns via `return` or `?`, calls run for the blocks being exited, innermost first. Top-level calls registered with `defer` run at the end of the program.
- Each loop iteration registers its own calls. `break` and `continue` run only the calls for the blocks they exit. In a `for` loop, `continue` runs them before the update.
- A runtime stop ends execution immediately. This also applies to a stop inside a deferred call.

Use a `void` function with by-value arguments. To keep a borrowed slice, make a copy with `array_copy`. The spelling `defer(x);` still calls a function named `defer` immediately.

Follow the API's rules for who owns a resource and how to cancel an asynchronous operation. See [execution order and resource release](../design/scope-exit.en.md).

## Types

The first four rows list [built-in types](../../src/ast.rs). Cerune reserves their names. Declaring a function or a type with one of these names produces an error at the declaration.

| Kind | Notation | Meaning |
| --- | --- | --- |
| Boolean | `bool` | `true` or `false` |
| [Integers](../../src/types.rs) | `i8`, `i16`, `i32`, `i64`, `u8`, `u16`, `u32`, `u64` | `i` indicates signed and `u` unsigned. The number of bits determines the range. |
| Floating point | `f32`, `f64` | Single and double precision |
| [Strings](#strings) | `string` | Immutable UTF-8 text |
| [Fixed arrays](#fixed-arrays) | `[T; N]` | A positive number `N` of elements of type `T`. The length is part of the type. |
| [Dynamic arrays](#dynamic-arrays) | `[T]` | Zero or more elements of type `T`. The length is determined at runtime. |
| [Tuples](#tuples-and-destructuring-declarations) | `(i64, bool)`, `(i64,)` | The count, order and types of the elements determine the type. A single element needs a trailing comma. |
| [Named product types](#named-product-types) | `type Point { x: i64, y: i64 }` | A value with all the named fields |
| [Sum types](#sum-types-and-match) | `enum State { Waiting, Ready }` | One of the alternatives. Each alternative can have its own fields. |
| [Function types](#passing-functions-as-values) | `fn(i64) -> bool` | Named functions or closures with matching parameter and result types |

[Type parameters](../design/generic-functions.en.md) work with `type`, `enum` and functions. In `Pair<string>`, for instance, `string` takes the place of `T` in `Pair<T>`. Functions can also take array lengths as parameters. [Choosing types](../design/type-choices.en.md) shows how to select a type for a particular use.

In the development build, the [type alias](../design/type-aliases.en.md) `type Mass = i64;` gives weights the name `Mass`, with the same type as `i64`. The [parcel selection example](../../examples/parcel_types.ceru) also declares `type Batch<T> = [T];` and `type Predicate<T> = fn(T) -> bool;`. Then `Batch<Mass>` means `[i64]` and `Predicate<Mass>` means `fn(i64) -> bool`.

Use `infer` to request type inference and `mut` to permit reassignment. A parameter written as `borrow values: [T]` [borrows an array for reading during the call](../design/slice-parameters.en.md). The result annotation `-> void` marks a function that returns no value.

Each backend maps supported types to its own representations. The C, LLVM, QBE, WAT and Native backends all support strings. The next table shows how Cerune represents booleans and numbers in generated C.

```text
Cerune    C
bool      bool
i8        int64_t
u8        int64_t
i16       int64_t
u16       int64_t
i32       int64_t
u32       int64_t
i64       int64_t
u64       uint64_t
f32       float
f64       double
```

The following table lists the integer ranges.

| Type | Minimum | Maximum |
| --- | --- | --- |
| `i8` | -128 | 127 |
| `u8` | 0 | 255 |
| `i16` | -32768 | 32767 |
| `u16` | 0 | 65535 |
| `i32` | -2147483648 | 2147483647 |
| `u32` | 0 | 4294967295 |
| `i64` | -9223372036854775808 | 9223372036854775807 |
| `u64` | 0 | 18446744073709551615 |

A `u8` represents values from 0 to 255. Storage depends on the target. In generated C and [x86-64 Native code](../../src/codegen/x86_64/layout.rs), an integer array element or record field currently occupies eight bytes for both `u8` and `i64`.

Use [`std:fs::bytes`](#file-reads-and-new-file-creation) to read binary files and save new ones. Use `call_bytes` from `std:ffi` to [pass bytes to a registered C function](../design/c-ffi-bytes.en.md). For example, when you pass four `u8` elements, C can read four contiguous bytes for the duration of the call.

## Booleans and comparisons

`bool` has two values, `true` and `false`. The `!` operator negates a boolean value.

```cerune
enabled: bool = true;
disabled: bool = !enabled;
```

`==` and `!=` compare numbers, booleans, strings, arrays, products, or sums of the same type. Evaluate operands once, left to right. Aggregates compare recursively in index/declaration order; sums compare tags and only the active payload. The first unequal member ends comparison. Numeric types additionally support `<`, `<=`, `>`, and `>=`. A comparison always produces `bool`.

```cerune
same: bool = enabled == true;
small: bool = 1 + 2 < 4;
different: bool = 0.1f32 != 0.2f32;
```

Boolean ordering and arithmetic are not supported. Comparisons do not perform implicit numeric conversion.

## Combining conditions with logical operators

`&&` returns `true` when both operands are `true`; `||` returns `true` when at least one is `true`. Both operands must have type `bool`, and the result is `bool`. Numbers such as 0 and 1 are not treated as Booleans.

Evaluate the left operand once, then decide whether to evaluate the right operand. This is short-circuit evaluation:

| Operation | Evaluate the right operand when | Result when skipped |
| --- | --- | --- |
| `left && right` | The left operand is `true` | `false` |
| `left \|\| right` | The left operand is `false` | `true` |

```cerune
count: i64 = 0;
print(count != 0 && 12 / count > 2); // false; the division is not executed
values: [i64; 2] = [4, 9];
index: i64 = 2;
print(index == 2 || values[index] == 9); // true; the out-of-bounds element is not read
```

When needed, the right operand is evaluated exactly once. Calls, effects such as `print`, and runtime checks in a skipped operand are not executed. Failure in the left operand or a required right operand still stops execution normally; errors are not suppressed.

Name resolution and type checking still apply to both operands. `false && missing` and `true || 1` are compile errors even though the right operand would not execute.

Precedence from strongest to weakest is unary operations, multiplication/division/remainder, addition/subtraction, shifts, ordering comparisons, equality comparisons, `&`, `^`, `|`, `&&`, then `||`. Thus `a < b && c == d || ready` means `((a < b) && (c == d)) || ready`. Repeated operators associate to the left; parentheses change grouping. `a < b < c` is not a range comparison.

Logical operators work anywhere a `bool` expression is accepted, including bindings, function arguments/results, array elements, and product fields, not only conditions. The [short-circuit example](../../examples/short_circuit.ceru) includes array traversal.

Cerune IR retains `and.short_circuit.bool` and `or.short_circuit.bool`. Lowering uses conditional jumps in bytecode, `&&`/`||` in C, branches in LLVM/QBE/Windows x86-64, and a Boolean-producing `if` in WAT. It never evaluates the right operand eagerly before selecting a result.

## Numeric literals

Integer literals use an explicit suffix if present, otherwise the expected integer type from context, and default to `i64` only when no type information is available.

```cerune
x: i64 = 42;
```

An integer literal remains a sequence of decimal digits until its type is known. Once its type is resolved, that type's range is checked and an out-of-range value is a compilation error. The sign is parsed as unary `-`, but `-9223372036854775808` is accepted as the minimum `i64` value.

Integer suffixes are `i8`, `u8`, `i16`, `u16`, `i32`, `u32`, `i64`, and `u64`. Unsuffixed numbers receive expected types from declarations, assignments, arguments, returns, fields, and array elements. Without an outer expected type, already typed values in the same arithmetic expression supply the type.

```cerune
count: i32 = 4;
first: infer = count + 1;
second: infer = (1 + 2) + count;
explicit: infer = 3000000000u32;
default: infer = 1 + 2; // no type information, so i64
```

`first` and `second` have type `i32`, independent of operand order. Already typed variables and suffixed literals are not reinterpreted; operations between different types fail type checking. Integer literals are not reinterpreted as floating-point values. Comparison results are `bool`, separately from their integer operand types.

An array declared with `infer` still derives its element type from the first element. `[1i32, 2]` is `[i32; 2]`, but `[1, 2i32]` is an error because the first element defaults to `i64`. An explicitly typed `[i32; 2]` accepts `[1, 2]`. Array indices remain `i64`; use `values[i64(index)]` for a `u32` position.

Floating-point literals without a suffix are contextually typed when an explicit floating-point type is available.

```cerune
a: f32 = 0.1 + 0.2;
b: f64 = 0.1 + 0.2;
```

That distinction is resolved in Cerune IR before backend lowering.

For example, the C backend may emit:

```c
float cerune_a = (0.1f + 0.2f);
double cerune_b = (0.1 + 0.2);
```

When no expected floating-point type is available, an unsuffixed floating-point literal defaults to `f64`.

```cerune
x: infer = 0.1 + 0.2;
```

Here `x` is inferred as `f64`.

A literal suffix can explicitly select its type:

```cerune
a: infer = 0.1f32 + 0.2f32;
b: infer = 0.1f64 + 0.2f64;
```

Scientific notation is also accepted for floating-point literals:

```cerune
x: f64 = 1.5e-3;
```

## Type checking

The four arithmetic operations require both operands to have the same type. Remainder and bit operations are restricted to integer types.

```text
i8 op i8 -> i8
u8 op u8 -> u8
i16 op i16 -> i16
u16 op u16 -> u16
i32 op i32 -> i32
u32 op u32 -> u32
i64 op i64 -> i64
f32 op f32 -> f32
f64 op f64 -> f64
```

Each floating-point operation rounds to its type using round-to-nearest, ties-to-even. Multiplication and addition must not contract into FMA when this changes the result. Signed zeros are preserved; NaN payloads need not match across routes. See the [rounding contract, external compiler conditions, and examples](../design/float-rounding.en.md).

Integer `+`, `-`, `*`, and signed integer unary `-` stop execution when their result is outside that integer type's range. They do not silently wrap from one end of the range to the other. Integer division by zero and division of the minimum signed integer value by `-1` also stop execution. Unary minus is rejected for unsigned `u8`, `u16`, and `u32`, including `-0u8` and `-0u32`. Integer division rounds toward zero.

In v0.7.0, import `"std:runtime" as rt` and use `rt::attempt::<u8>(255u8 + 1)` to receive `Err` with `integer-overflow` and the location of the addition. See [handling arithmetic failures](../design/runtime-diagnostics.en.md) and the [packet size example](../../examples/runtime_arithmetic.ceru).

With `d` equal to zero, `rt::attempt::<bool>(d != 0 && 8 / d > 1)` stops evaluating after the left operand and returns `Ok` with `false`. For the same input, `rt::attempt::<bool>(8 / d > 1)` evaluates the division and returns `Err` with `division-by-zero` and the location of the division. [Boolean example](../../examples/runtime_boolean.ceru)

The Cerune VM diagnoses the failing operation kind, type, bytecode instruction index, and source location. Generated C, LLVM IR, QBE IR, WebAssembly Text, and Windows x86-64 assembly retain corresponding checks or traps, making the enforcement point observable.

When mixing numeric types, specify the conversion explicitly.

For example, the following expression is a type error because its operands are `i64` and `f64`:

```cerune
x: infer = 1 + 0.1;
```

Explicit binding types are checked against the resolved expression type:

```cerune
x: f32 = 0.1 + 0.2;
```

The `f32` binding supplies the expected type to unsuffixed floating-point literals, so the expression is evaluated as `f32`.

This decision is recorded in Cerune IR and is not recomputed by individual backends.

Comparison operands must also have the same type. Cerune IR exposes the operand type separately from the resulting `bool` type.

## Compute at a fixed bit width

A register or a hash may need the low N bits of a result for the next step. Write these three operations like function calls. Both operands and the result have the same integer type.

| Expression | Result | Calculation |
| --- | --- | --- |
| `wrapping_add(255u8, 1u8)` | `0` | Low eight bits of 256 |
| `wrapping_sub(0u8, 1u8)` | `255` | Low eight bits of −1 |
| `wrapping_mul(100i8, 2i8)` | `-56` | Low eight bits of 200 interpreted as signed |

```text
255u8 + 1u8                → integer-overflow
wrapping_add(255u8, 1u8)   → 1 00000000 → 00000000 → 0u8
```

N is the width of the type. Reduce the mathematical result modulo 2ᴺ, then interpret signed results in two's complement. Each argument runs once, left to right, before the operation. In `wrapping_mul(255u8 + 1u8, 0u8)`, execution stops at the `+` in the first argument.

The same rule applies in a constant such as `const LAST: u8 = wrapping_sub(0, 1);`. A function declared under that name in the current module takes precedence. Inspect the operation names with `emit-ir` and `emit-bytecode`. The [folding record](../design/ssa-constant-folding.en.md) identifies expressions replaced with constants.

In the [register and hash example](../../examples/wrapping.ceru), a `u32` sum smaller than its left operand signals a carry. The example then hashes the bytes of `hello`, keeping the low 32 bits after each multiplication.

## Remainder and bit operations

Bits are the zeros and ones that represent a number. A `u8` can be viewed as eight switches. Remainder and bit operations support all eight implemented integer kinds, not Boolean or floating-point values.

| Operation | Meaning | Example |
| --- | --- | --- |
| `a % b` | Integer remainder | `7 % 3` is `1` |
| `a & b` | Keep bits set in both values | `6u8 & 3` is `2u8` |
| `a \| b` | Set bits present in either value | `6u8 \| 3` is `7u8` |
| `a ^ b` | Set bits present in exactly one value | `6u8 ^ 3` is `5u8` |
| `~a` | Complement bits within the original type's width | `~0u8` is `255u8` |
| `a << b` | Shift left by b bits; fail outside the type's range | `3u8 << 2` is `12u8` |
| `a >> b` | Shift right by b bits | `12u8 >> 2` is `3u8` |

Binary operands must have the same integer kind, including the shift count, and the result retains that kind. Context can type unsuffixed literals, so `value: u8 = 1 << 3;` is valid. Already typed values are never implicitly converted.

Remainder agrees with division truncated toward zero. A nonzero remainder has the dividend's sign: `-7 % 3` is `-1`, and `7 % -3` is `1`. A zero divisor stops execution. The minimum signed value modulo `-1` is `0` and succeeds, unlike the corresponding division.

Shift counts must be nonnegative and less than the original type's bit width. Even `0u8 << 8` fails. Left shift succeeds only if the mathematical product by 2 to the power b fits the original type. `128u8 << 1` fails instead of wrapping to zero. A deliberately bit-discarding left shift is a separate operation and is not implemented.

Signed bit operations use two's complement semantics. Signed right shift preserves the sign: `-3i8 >> 1` is `-2i8`. Unsigned right shift fills high bits with zeros. Right shift discards low bits, and its rounding for negative values differs from integer division.

These binary operations evaluate the left operand and then the right operand, each once. If the left fails, the right is not executed. `&` and `|` do not short-circuit: `0u8 & (1u8 % 0)` fails. An enclosing `&&` or `||` can still skip an entire right operand containing these operations.

Comparisons bind more tightly than bit operations; write `(flags & mask) != 0` to test bits. See [bit flags](../../examples/bit_flags.ceru), [ring buffer](../../examples/ring_buffer.ceru), and [subset sum](../../examples/subset_sum_bits.ceru).

Cerune IR and bytecode retain the operation and original kind, such as `rem.u8`, `bit_and.u8`, `bit_or.u8`, `bit_xor.u8`, `bit_not.u8`, `shl.checked.u8`, and `shr.u8`. VM failures retain the source `NodeId` and `Span`. Out-of-range results, invalid shift counts, and a zero remainder divisor have distinct diagnoses.

## Explicit numeric conversions

Exact, value-preserving numeric conversion has two equivalent spellings:

```cerune
value: i64 = 42;
compact: infer = i64(value);
explicit: infer = convert<i64>(value);
```

All pairs among `i8`, `u8`, `i16`, `u16`, `i32`, `u32`, `i64`, `u64`, `f32`, and `f64` support explicit conversion. Conversion succeeds only if the destination preserves the value; otherwise execution stops. It does not truncate, round, or wrap. Conversions involving `bool`, arrays, or product types are not supported.

```cerune
count: u32 = 3000000000;
wide: i64 = i64(count);
back: u32 = convert<u32>(wide);
```

Every `i32` fits in `i64`, but `u32` to `i32` can fail despite equal bit widths. VM conversion failures retain both source and destination types.
`value: i32 = 2147483648;` is a compile-time literal error; `i32(2147483648)` evaluates an `i64` value and then fails conversion at runtime.

Both spellings evaluate the expression inside parentheses exactly once. The destination type is not passed into the input expression to change its arithmetic. A nonnumeric input is a compile-time error. Exactly one argument is required; a trailing comma is allowed. Conversion produces a value and cannot be used as a standalone statement.

### Floating-point conversions

| Conversion | Success condition |
| --- | --- |
| Integer to float | The integer is exactly representable in the destination |
| Float to integer | The value is finite, has no fractional part, is in range, and is not negative zero |
| `f32` to `f64` | All values except NaN; infinity and zero signs are preserved |
| `f64` to `f32` | The value is exactly representable and is not NaN; infinity and zero signs are preserved |
| Same type | The original value is kept, including NaN payload and sign bits |

```cerune
print(f64(1 / 2));       // 0: integer division happens first
print(f64(1) / f64(2));  // 0.5: floating-point division
print(i32(3.0));         // 3
print(f32(1.5));         // 1.5
// print(i32(3.7));      // fails: fractional part would be lost
// print(f32(16777217)); // fails: integer precision would be lost
// print(f32(0.1));      // fails: the input f64 value is not exactly representable as f32
// print(i32(-0.0));     // fails: an integer cannot preserve the zero sign
```

Exactness checks apply to the already evaluated input, not to an ideal mathematical result. Ordinary floating-point arithmetic and literal parsing still use floating-point rounding. These conversions do not add arbitrary precision or rounding operations. `f32(0.1f32)` preserves its already-rounded input; `f64(0.1f32)` widens that exact value and therefore differs from the `f64` literal `0.1`.

Floating-point conversion failures record source/destination types, reason, and source origin. Reasons distinguish range, precision, nonfinite input for integer conversion, NaN when changing float types, and negative zero for integer conversion. Explicit truncation uses the separate `trunc` operation below.

### Truncating the fractional part

`trunc<T>(value)` converts an `f32` or `f64` toward zero to integer type `T`: `i8`, `u8`, `i16`, `u16`, `i32`, `u32`, `i64`, or `u64`.

| Input | Result |
| --- | --- |
| `trunc<i64>(3.7)` / `trunc<i64>(-3.7)` | `3` / `-3` |
| `trunc<u8>(255.9)` / `trunc<i8>(-128.9)` | `255` / `-128` |
| `trunc<u64>(-0.9)` / `trunc<u64>(-0.0)` | Both yield `0` |
| `trunc<u8>(256.0)` / `trunc<u8>(-1.0)` | Stop with `conversion-out-of-range` |
| NaN or either infinity | Stop with `conversion-not-finite` |

The input is evaluated once, then checked for nonfinite values and for the range of the truncated integer, in that order. The destination does not change input type inference. Integer inputs and floating-point destinations are compile-time errors. Exactness checks for `convert<T>` and `T(value)` remain unchanged.

It works in `const` evaluation and functions with explicit type arguments. `trunc` is not a keyword; ordinary function and variable names remain available. Built-in `trunc<T>(value)` is distinct from user-defined `trunc::<T>(value)`.

IR and bytecode retain `convert.trunc`; backend IR retains `Rounded { rounding: Truncate, overflow: Checked }` along with types and source origins. See the [design](../design/truncating-conversions.en.md) and [example](../../examples/truncating_conversions.ceru).

### Choosing rounding and saturation

These operations accept the same inputs and destinations as `trunc<T>`. Evaluate the input once, round it, then check the integer range.

| Operation | Rule | `2.5` / `-2.5` |
| --- | --- | --- |
| `floor<T>(x)` | Toward negative infinity | 2 / -3 |
| `ceil<T>(x)` | Toward positive infinity | 3 / -2 |
| `round<T>(x)` | Nearest; ties away from zero | 3 / -3 |
| `round_ties_even<T>(x)` | Nearest; ties to even | 2 / -2 |

Ordinary variants stop with `conversion-not-finite` for NaN/infinity and `conversion-out-of-range` when the rounded result exceeds the range. Negative zero becomes integer zero. Invalid types or argument counts are compile-time errors.

All five operations also have `saturating_` variants. For example, `saturating_round<u8>(300.0)` yields 255. Values below the minimum and negative infinity become the minimum; values above the maximum and positive infinity become the maximum; NaN becomes zero. Failures while evaluating the input are not caught.

Rounding and overflow policies remain in AST, IR, bytecode, and backend IR; textual output distinguishes `convert.round` from `convert.saturating_round`. Constant IR retains both the original expression and its evaluated result. See the [generation and observation design](../design/rounding-conversions.en.md), [rounding example](../../examples/rounding_conversions.ceru), and [saturation example](../../examples/saturating_conversions.ceru). Names are not keywords and remain available for ordinary functions, comparisons, and explicit generic calls.

### Observing conversions

If input evaluation fails, the diagnostic points to that operation. For example, `i64(1 / 0)` stops at division before conversion is reached.

Cerune IR retains source/destination types, input, original spelling, and source location. Both spellings use the same operation kind; spelling is origin information. Integer-only conversions retain `ConvertInteger` and bytecode such as `convert.checked i32 -> u32`. Conversions involving floats use `ConvertNumeric` and `convert.exact i64 -> f64`. Both instructions retain the corresponding Cerune IR `NodeId` and `Span`.

C, LLVM, QBE, WAT, and Windows x86-64 retain integer values in 64-bit storage and check narrower integer destinations. Floating-point conversions retain a typed operation in backend IR and generate checks before accepting a changed representation. Same-type conversions need no native instruction; they remain explicit in Cerune IR and bytecode. Integer-to-`i64` conversions also need no extra native operation; float-to-`i64` conversions still require checks.

Functions and types cannot be defined with the built-in type names `bool`, `i8`, `u8`, `i16`, `u16`, `i32`, `u32`, `i64`, `u64`, `f32`, `f64`, or `string`; these are diagnosed at the definition. `convert` is not a keyword: ordinary calls such as `convert(value)` and comparisons such as `convert < limit` remain available. The `convert<type>(expression)` form is a built-in conversion whose meaning does not change when a user function named `convert` exists. User-defined generic functions use the call syntax `name::<type>(expression)`.

## Using standard modules

Write `import "std:num::format" as fmt;` to call `fmt::decimal_u64(6896u64)` and get `"6896"`. See [Format an integer as a string](#format-an-integer-as-a-string) to display the same value in decimal and hexadecimal.

The [elapsed time example](../../examples/time/elapsed.ceru) calls `monotonic_ns()` from `std:time` before and after a calculation.

With `import "std:gui" as gui;`, call a bundled function as `gui::button(1, "Add one")`. [Counter](../../examples/gui/counter.ceru) uses the button ID `1` to identify the action.

```text
gui::begin → gui::button → gui::present     Send a frame
                                  ↓
        Update count ← gui::next_event     Read an event
```

When `gui::next_event()` returns `gui::ACTIVATE` with ID `1`, increment the counter and send the next frame. Try [running Counter](../../examples/gui/README.en.md) and [recording and replaying events](../design/gui.en.md).

The [standard module guide](../design/standard-modules.en.md) lists import names for drawing, files, subprocesses, SQLite and TCP, and explains how to inspect source locations.

## Output

`flush();` is a built-in statement that hands pending stdout output to its connection. It has no arguments or result, and `flush` is reserved. Failure stops subsequent execution and diagnoses the operation and source origin. It does not guarantee screen rendering or durable storage. HIR/MIR/SSA/VM and all generated routes support it; the operation is observable as `flush.stdout`. See the [contract and coverage](../design/standard-io.en.md) and [example](../../examples/io_protocol/explicit_flush.ceru).

`print(expression);` accepts booleans, numbers, strings, fixed arrays, products, and sums across all routes. Aggregate formats include `[1, 2]`, `{x: 1}`, and `Found{text: "空"}`, quoting and escaping nested strings. Evaluate the entire argument before display, then append one LF. See [formats and generation](../design/aggregate-values.en.md).

Cerune keeps floating-point output precise enough to expose the behavior being observed.

Negative zero is printed as `-0`, preserving its sign rather than normalizing it to `0`.

The current formatting policy is:

```text
bool   `true` or `false`
i8 / u8 / i16 / u16 / i32 / u32 / i64 / u64    integer output
f32    9 significant digits
f64    17 significant digits
```

Significant digits include the integer part, not just digits after the decimal point. Finite values are printed with enough precision to recover the original value when parsed as the same type. Unnecessary trailing fractional zeros are omitted.

After rounding to the significant-digit limit, a decimal exponent below `-4` or at least the precision selects scientific notation using `e`. Other values use fixed notation. Exponents include a sign and at least two digits. For example, `1e-20` prints as `9.9999999999999995e-21`, not `0`. This means approximately ten to the power minus twenty; the longer digits expose the approximation stored in `f64`.

Printing does not change the value. `1.0 + 1e-20 == 1.0` is `true` because of arithmetic rounding, not because printing discards small values. See the [small-values example](../../examples/small_values.ceru).

The VM formats values by these rules. Generated C, LLVM, QBE, and Native use `snprintf` with `%.9g` and `%.17g`. WAT receives formatted bytes and complete lengths using `format_f32_v1` and `format_f64_v1`, validates them, then writes through `write_stdout_v1`.

WAT formats integers and Booleans in generated code. All ordinary output, including strings, quoting, and punctuation, uses the [versioned host contract](../design/wat-output-host.en.md), preserving requested/accepted counts and origins on partial failure without exposing internal memory.

The VM prints infinities as `inf` and `-inf`, and NaN as `NaN`. Generated-code spellings of special values depend on the target runtime. Decimal `print` output does not distinguish NaN payloads.

For example, an `f32` calculation such as:

```cerune
x: f32 = 0.1 + 0.2;
print(x);
```

may visibly produce the floating-point approximation rather than a shortened decimal representation.

Backends are responsible for preserving the observable print behavior while implementing it according to their own target conventions.


## Compiler input limits

Syntax/expression depth and per-file, total-byte, and file-count budgets are checked. Excess stops compilation with a diagnostic and preserves existing artifacts. See [compiler input limits](../design/frontend-limits.en.md) for defaults and Rust API configuration.
