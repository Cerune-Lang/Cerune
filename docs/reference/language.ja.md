# Cerune言語リファレンス

[English](language.en.md)

Cerune v0.13.0 の式と文を解説します。開発版の例にはその旨を記しています。次の文法には v0.14.0 開発版の型の別名とブロックの書き方も含みます。

## 文法

`let` は通常の宣言、タプルの分解、`for` の初期化、配列を反復するときの宣言と、列挙型の値を取り出す `binding-else` で省略できます。`let mut total: infer = 0;` と `mut total: infer = 0;` は同じ意味です。通常の宣言では変数名の後に `:` を書きます。定数・引数・フィールド・`for` の更新節はそれぞれの文法に従います。`let: i64 = 1;` のように `let` を変数名として使うこともできます。整形での保持・表示・非表示は[fmt](cli.ja.md#ソース整形)を参照してください。

[構文プロファイル](../design/syntax-profile.ja.md)の `[syntax]` で、プロジェクトで使う `let` と `infer` の表記を個別に選べます。v0.14.0 開発版では、ブロックの書き方を `blocks` で、`if`、`else if`、`while` の[条件全体を丸括弧で囲むかどうか](../design/syntax-profile.ja.md#条件全体を丸括弧で囲むか選ぶ)を `conditions` で選べます。例えば `if n > 0` と `if (n > 0)` は同じ条件です。名前付き関数で [1 つの式を返すときの書き方](../design/syntax-profile.ja.md#関数の戻り値を式で書く)は `function_bodies` で選べます。

単独実行と設定を省いたプロジェクトでは、有効な表記を混ぜて使えます。どの表記でも、型推論、名前の解決、変数の有効範囲、可変性、評価順、停止条件には同じ規則が適用されます。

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

配列を借りて読む引数は `borrow weights: [i64]` のように書きます。開発版では `type Batch<T> = [T];` と[型の別名](../design/type-aliases.ja.md)を宣言し、`borrow weights: Batch<i64>` とも書けます。

v0.14.0 開発版では `type Report { readings: [i64] }` のような[名前付き積型](../design/borrowed-records.ja.md)にも `borrow` を付けられます。`count(borrow report)` は呼び出し中に元の配列を読み、`return report;` は呼び出し元に独立した値を返します。変数や仮引数のほか、フィールドや[配列の要素](../design/borrowed-records.ja.md#配列から-1-件を借りる)も指定できます。`count(borrow reports[i])` は `i` を一度評価し、選んだレコードをそのまま読みます。

変数束縛は標準では不変です。`mut`を付けた束縛だけが再代入できます。式から参照できるのは、その式より前に宣言された変数束縛だけです。

初期値を持つ通常の変数宣言では、`:` の後に型名を書くか、`infer` または `: =` で型を推論させます。

```cerune
count: i64 = 42;
single: f32 = 0.1 + 0.2;
double: f64 = 0.1 + 0.2;
value: infer = count * 2;
doubled: = count * 2;
```

`infer`は型推論を明示的に要求します。`infer`自体が実行時の型になることはありません。

`value: = expression;` は初期値から型を決めます。配列の反復でも `for (value: in values)` と書けます。どちらも `:` が新しい名前の宣言を示します。`let` と `mut` の扱いは `infer` を書いた場合と同じです。定数・関数の引数と戻り値・フィールドには型を明記します。[型の決め方とソース位置](../design/infer-omission.ja.md)も参照してください。

## コメント

`//` から行末までは行コメントです。`/*` と `*/` で囲むと、式の途中にも、複数行にわたっても説明を書けます。入れ子のブロックコメントでは、`*/` が現れるたびに一番内側のコメントが閉じます。

```cerune
/* 12 枚を均等に配る。
   /* 1 人あたりの枚数を求める。 */
*/
print(12 / /* 人数 */ 3);
print("/* text */");
```

[実行例](../../examples/formatting/comments.ceru)の出力は `4` と `/* text */` です。文字列中の記号は文字として扱います。コメントは空白と同じなので、`a/**/b` は二つの名前です。割り算の直後にコメントを置くときは、`/ /* 人数 */` のように空白を入れてください。`//` と続けると行コメントが始まります。

コメントを閉じ忘れると、診断にファイル名と、閉じていない一番外側の `/*` の位置が表示されます。[整形時の扱い](../design/formatting.ja.md)も参照してください。

## 文字列

`string`はUTF-8の文字列です。二重引用符で囲んで書き、空の文字列`""`や日本語も使えます。

```cerune
mut text: string = "こんにちは";
saved: infer = text;
text = "こんばんは";
print(saved);                  // こんにちは
print(text);                   // こんばんは
print(saved == "\u{3053}んにちは"); // true
```

文字列の中身は直接書き換えません。`mut`は、その名前に別の文字列を代入できる指定です。代入しても、別の変数に保存した値は変わりません。文字列は関数の引数・戻り値、構造体のフィールドと既定値、固定長配列の要素にも使えます。`mut`な文字列配列では、要素を別の文字列に置き換えられます。

文字列内で使えるエスケープは次のとおりです。

| 表記 | 値 |
| --- | --- |
| `\"` | 二重引用符 |
| `\\` | バックスラッシュ |
| `\n` / `\r` / `\t` | 改行（LF）/ 復帰（CR）/ タブ |
| `\0` | NUL（文字列の終わりではなく、値の一部） |
| `\u{...}` | 1〜6桁の16進数で指定したUnicodeスカラー値 |

`\u{...}`は`0`〜`10FFFF`の範囲で、サロゲート領域`D800`〜`DFFF`を除きます。不正なエスケープや閉じていない引用符は、元のソース位置付きで診断します。引用符の間にソース上のLFやCRを直接書くことはできません。改行には`\n`などを使います。

`==` と `!=` は、途中の NUL を含めて文字列全体の UTF-8 バイト列をそのまま比べます。大文字と小文字や、Unicode の正規化形式が異なる `"é"` と `"e\u{301}"` を区別します。たとえば `"a\0b" != "a"` は `true` です。

`byte_len(text)` は UTF-8 のバイト数、`std:string` の `scalar_count(text)` は Unicode スカラー値の個数を `i64` で返します。`"桜"` は3バイトで1個、`"e\u{301}"` は3バイトで2個です。NUL、CR、LF もそれぞれ1個と数えます。`text[i]` は、先頭を 0 とする `i64` の添字で UTF-8 の1バイトを `u8` として読みます。`"桜"[1]` は `161u8` です。負の添字と `byte_len(text)` 以上の添字では、その添字式の位置で `integer-conversion-out-of-range` により停止します。範囲外を値で受け取るには `str::try_byte_at` を使います。数値への変換には `std:num` や `std:num::float` の関数を明示的に呼びます。

v0.14.0 開発版では、[`std:string::scalars`](../design/standard-library.ja.md#utf-8-の位置から一つ読む) の `next` が指定した位置から Unicode スカラー値を一つ読み、`fold` が先頭から順に集計します。`next("桜", 0)` で得る `Scalar` の範囲は `0..3`、位置 1 から読んだ結果は `Read::Inside` です。

`print`は文字列の内容をそのまま出力し、末尾にLFを加えます。一方、Cerune IRとbytecodeのテキスト表示は、改行や制御文字をエスケープします。値として解釈された内容と、元の引用符付き表記のUTF-8バイト範囲（Span）を区別して保持します。

文字列は全出力経路に対応します。LLVMとQBEでは[CLIのターゲット指定](cli.ja.md#llvmのターゲット指定)が必要で、省略するとlowering前にソース位置付きで診断します。使われない型定義・関数・分岐に含まれる文字列も対象です。直接アセンブリはWindows x64とLinux x86-64に対応し、ネイティブオブジェクトではターゲットの明示が必須です。WATはWebAssemblyのホスト出力契約を使います。

C生成ではデータ参照とバイト数の組で表現し、静的文字列は実行終了まで、動的文字列は最後の解放まで内容を保持します。文字列を使う生成プログラムは、Windowsでも標準出力をバイナリモードにし、LFやCRを自動変換しません。表現と寿命の詳細は[文字列の設計](../design/strings.ja.md)を参照してください。

### 文字列の順序を調べる

`std:string::order` は、先頭から UTF-8 の各バイトを `u8`（0〜255）として比べます。最初に値が異なる位置で、小さいバイトを持つ文字列が先に並びます。片方がもう片方の先頭にすべて一致するときは短い方が先です。空文字列は長さが 1 バイト以上のどの文字列よりも先に並びます。

| 関数 | 戻り値 |
| --- | --- |
| `compare(left: string, right: string) -> i64` | 左が先なら `-1`、全バイトと長さが同じなら `0`、右が先なら `1` |
| `less(left: string, right: string) -> bool` | 左が先のときだけ `true`。同じ文字列では `false` |

```cerune
import "std:string::order" as order;

print(order::compare("add", "address"));  // -1
print(order::compare("海", "海"));        // 0
print(order::compare("a\0b", "a\0a"));    // 1
print(order::less("e\u{301}", "é"));      // true
print(order::less("海", "海"));           // false
```

`"a\0b"` と `"a\0a"` は NUL の次のバイトで順序が決まります。`"e\u{301}"` は `0x65`、`"é"` は `0xc3` で始まるので、前者が先に並びます。

### 文字列を連結する

`concat(left, right)`は二つの`string`を左から一度ずつ評価し、内容を順につないだ不変の`string`を返します。NUL・CR/LF・Unicodeの表記をバイトのまま保持します。関数返却、配列、構造体、enum、既定値、`const`でも使えます。組み込み名のため同名の関数は定義できません。

```cerune
mut text: string = concat("こんにちは、", "世界");
saved: string = text;
text = concat(text, "！");
print(saved); // こんにちは、世界
print(text);  // こんにちは、世界！
```

結果が空なら静的な空文字列を使い、それ以外は新しく確保します。右辺の評価後に旧値を解放するため、自己代入や旧値を引数に使う再代入も有効です。動的内容の既定予算は64 MiBで、`--string-heap-limit <bytes>`により実行前に変更できます。定数評価は独立した64 MiBです。[所有・寿命と失敗の契約](../design/dynamic-data.ja.md)を参照してください。

### 文字列の一部を探す

`std:string` の次の関数は、元の文字列内の UTF-8 バイト位置を使います。先頭が 0 で、`start` から `end` の直前までが対象です。

| 関数 | 結果 |
| --- | --- |
| `valid_range(text, start, end)` | `0 <= start <= end <= byte_len(text)` を満たし、両端が Unicode スカラー値の先頭か文字列の末尾なら `true` |
| `range_equals(text, start, end, expected)` | 範囲全体が `expected` とバイト単位で一致すれば `true`。無効な範囲は `false` |
| `find_in(text, start, end, needle)` | 範囲内に収まる最初の一致を、元の文字列の位置で `Option<i64>` に入れて返す。空の検索語は `Some(start)`、無効な範囲や一致なしは `None` |

```cerune
import "std:string" as str;
text: string = "海|print|printf";
print(str::find_in(text, 4, 14, "|"));        // Some{value: 9}
print(str::range_equals(text, 4, 9, "print")); // true
print(str::valid_range(text, 1, 3));           // false
```

[項目を探す例](../../examples/string_range.ceru)では、検索結果の位置を次の比較にそのまま使えます。文字列として取り出すときは `slice(text, start, end)` を使います。

### 配列の文字列を区切り文字でつなぐ

`std:string` の `join(borrow parts: [string], separator: string) -> string` は、隣り合う要素の間に区切り文字を入れます。固定長配列と動的配列のどちらも、全体または指定した範囲を渡せます。

```cerune
import "std:string" as str;
fields: [string; 3] = ["東京", "", "横浜"];
print(str::join(borrow fields, ","));       // 東京,,横浜
print(str::join(borrow fields, ""));        // 東京横浜
print(str::join(borrow fields[1..3], "/")); // /横浜
```

空の要素も 1 件として数えます。範囲が空なら `""`、1 件ならその文字列を返します。[駅名をつなぐ例](../../examples/string_join.ceru)と[作業配列の使用量](../design/strings.ja.md)も参照してください。

### UTF-8のバイト数

`byte_len(text)`は`string`を一つ受け取り、保持しているUTF-8のバイト数を`i64`で返します。引数は一度だけ評価します。

```cerune
print(byte_len(""));          // 0
print(byte_len("日本語"));    // 9
print(byte_len("\0\r\n"));  // 3
print(byte_len("\u{e9}"));    // 2
print(byte_len("e\u{301}"));  // 3
```

NULや改行も数え、Unicodeの正規化はしません。Unicodeスカラー値の数や、画面上の文字数・幅を返す操作ではありません。結果は常に`i64`で、小さい整数型へ代入するときは既存の明示変換を使います。

`byte_len`は組み込み操作名なので、同名の関数は定義できません。引数の数や型が違う場合、または結果を使わずに呼び出し文にした場合はソース位置付きで診断します。変数名と関数名の名前空間は従来どおり別です。関数の返却値、配列要素、フィールド、既定値にも適用できます。

`byte_len(f())`でも`f()`を必ず一度評価します。短絡評価で実行されない右辺は評価しません。引数の評価が範囲外アクセスなどで失敗した場合、長さの取得前に停止します。

## タプルと分解束縛

一つの計算から複数の値を受け取るときは、タプルにして返せます。[10進数の桁を取り出す例](../../examples/tuple_bindings.ceru)では、次に処理する整数と、最後の桁を表す ASCII コードを受け取ります。

```cerune
fn split_digit(n: i64) -> (i64, u8) {
    q: = n / 10;
    return (q, u8(48 + (n - q * 10)));
}

(q, digit): = split_digit(123);
print((q, digit));
```

この例の出力は `(12, 51)` です。入力には 0 以上の整数を使います。桁の値を計算してから 48 を足すので、最大の `i64` でも加算が範囲に収まります。

| 書き方 | 意味 |
| --- | --- |
| `(n)`、`(n,)` | 前者は括弧で囲んだ式、後者は要素が1個のタプル。型も `(i64,)` と書く |
| `(a, (_, b)): = value;` | 入れ子をたどって新しい名前を付ける。`_` は名前を付けずに値を受け取る |
| `let mut (x, y): (u8, bool) = (3, true);` | `x` と `y` の両方に再代入できる。`let` は省略可能。通常の宣言と同じく `:` を使う |
| `pair._0`、`pair._1` | 先頭、2番目の要素を読む。必要な値が複数あるときは分解して名前を付けられる |
| `Some { value: (key, _) }` | `match` や `binding-else` で選択肢を確かめ、先頭だけを `key` に受け取る。型名を含む書き方は[文字列を分割する例](../../examples/split_fields.ceru)を参照 |

タプルの型は要素の個数、順番、型で決まります。名前付きの `type` は同じ型の要素を持っていても、宣言した型名で識別します。型を明記した場合は、要素ごとにその型を使って式を検査します。同じ型のタプル同士を `==` と `!=` で比較できます。

分解する式を一度評価します。タプルを作るときは `_` に対応する要素も含めて左から順に評価し、途中で停止するとその位置で評価を終えます。停止前の出力と停止位置を記録できます。分解の各段で、要素の個数と入れ子が合うことをコンパイル時に確認します。一つの宣言に同じ名前を二度書くとエラーです。既存の変数を更新するときは `x = value;` のように代入先を一つ指定します。

[改行を探す例](../../examples/line_sizes.ceru)では、`(end, next): (i64, i64) = items::find_range(borrow data, borrow newline)?;` と書きます。`?` を使うときは成功時の型を明記します。`std:option` の `Some` なら改行の先頭と直後の位置を受け取り、`None` なら分解する前に関数から `None` を返します。`std:result` では `Ok` の値を分解し、`Err` なら同じ型のエラーをそのまま返します。

取り出した配列を更新しても元の値は保たれます。借りた区間を返したいときは `array_copy` で保存用の配列を作ります。[変換後の命令と保存方法](../design/product-types.ja.md)も参照してください。

## 名前付きproduct type

`type`は、複数のfieldを一つの値へまとめる名前付きproduct typeを定義します。型は名前で区別されるため、同じfieldを持つ二つの型も別の型です。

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

fieldの型は定義時に必ず指定し、`infer`は使用できません。既定値のないfieldは値を作るときに必要です。fieldは名前で指定するため、記述順は型定義と異なっても構いません。末尾のカンマも使用できます。

元の値を指定しない構築では、明示したfieldの式はソースに書いた順番で評価します。その後、省略したfieldの既定値を型定義順で評価します。Cerune IRでは、この順番と、値が明示されたか既定値から来たかを観測できます。

field accessには`.`を使い、`segment.start.x`のように入れ子にできます。fieldは直接変更できません。変更するときは新しい値を作り、`mut`な束縛へ全体を再代入します。

```cerune
mut point: Point = Point { x: 1.0, y: 2.0, };
point = Point { x: 3.0, y: point.y, };
```

積値を別の束縛へ入れた後で元の束縛へ再代入しても、先の値は変化しません。これは言語上の値としての規則です。各backendが物理的にどう配置・コピーするかは、生成物で観測できます。

`if` と `while` の条件では、名前に続く `{` から本文が始まります。作った値のフィールドをそのまま条件にするときは、値を丸括弧で囲みます。関数の引数に渡すときは、呼出しの丸括弧だけで書けます。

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

空のproduct type、空の構築式、無限サイズになる値による再帰型は現在サポートしません。積値全体の等値比較と`print`は[複合値の規則](../design/aggregate-values.ja.md)に従います。

詳細な設計と各backendの表現は[名前付きproduct typeの設計](../design/product-types.ja.md)で説明します。

### 構造体の更新式

`Point { ..original, x: 3 }`は、`original`から`x`だけを変更した新しい`Point`を作ります。

- 元の値は先頭に一つだけ指定し、一度評価してコピーします。その型は指定した名前付き型と同一でなければなりません。
- 続くフィールドの式は記述順に評価します。省略したフィールドは元の値から引き継ぎ、既定値を再評価しません。
- `Point { ..original }`と末尾のカンマも使えます。全フィールドを置き換える場合も、元の値の評価を省略しません。
- 未知・重複したフィールド、型不一致、後置・重複した元の値は診断します。直接のフィールド代入は許可しません。
- 元の値やコピー後の配列は独立です。失敗時は後続の式と代入を実行せず、停止前の出力と失敗式の位置を保持します。

[構文と評価順の設計](../design/product-updates.ja.md)と[実行例](../../examples/product_update.ceru)を参照してください。

## 動的配列

`[T]`は実行時の長さを持つ所有値です。`run`／`run-ir`／`run-vm`で実行でき、`emit-ir`／`emit-bytecode`／`emit-c`／`emit-llvm`／`emit-qbe`／`emit-wat`で処理を確認できます。生成C・LLVM・QBEは外部コンパイラでビルドし、WATはWasmへ変換して出力用ホスト関数のある環境で実行します。LLVM・QBEは`--target`の明示が必要です。`emit-asm`／`emit-obj`でも生成でき、Windows/Linuxの明示ターゲットに対して外部ツールでリンクします。

| 操作 | 意味 |
| --- | --- |
| `array_copy(values)` | 固定長・動的配列から独立した`[T]`を作る |
| `array_copy_range(values, start, end)` | 半開区間をコピー。境界は`i64`、空範囲も可 |
| `array_empty::<T>()` | 要素型 `T` だけを指定して長さと容量が 0 の `[T]` を作る。配列の使用量は 0 バイト。 |
| `array_repeat::<T>(value, count)` | 明示した型`T`の値を`i64`の個数だけ独立コピーして`[T]`を作る |
| `array_append(values, item)` | 固定長配列、動的配列、または借用引数（開発版）の要素に同じ型の 1 件を加え、独立した `[T]` を返す |
| `array_len(values)`・添字・表示・等値比較・`for … in` | 固定長配列と同じ規則。比較は同じ型同士、反復は開始時の独立コピー |
| `array_capacity(values)` | 動的配列 `[T]` を一度評価し、予約済みの枠数を `i64` で返す。4枠に1バイト読めば、長さは1、容量は4。 |
| `array_reserve(a, total);` | `mut` な動的配列を合計 `total` 枠（`i64`）に広げる。小さい値を指定しても容量は元のまま。長さと要素は保たれる。負の値では呼出し位置で停止する。 |
| `array_try_push(a, item)` | `mut` な動的配列変数の空き枠に1要素を追加する。成功は `true`、満杯は `false`。どちらも `item` を一度評価する。 |

`[1, 2]` は固定長配列です。動的配列にするときは `array_copy([1, 2])` と書きます。空の整数配列は `array_empty::<i64>()` で作れます。[`map` の実装](../design/collection-transform.ja.md)では、変換後の要素型を `U` として `array_empty::<U>()` を使います。

変数に代入したり、関数の引数や戻り値、レコードなどの一部として渡したりすると、入れ子の配列も独立した値としてコピーされます。`mut` で宣言した変数では、要素を更新したり、長さの異なる配列を代入したりできます。動的配列は型引数、モジュール、レコード、列挙型でも使えます。

`fn size<T>(items: [T]) -> i64` に `size(array_empty::<u8>())` と渡すと、明示した `u8` から `size` の `T` が決まります。

v0.14.0 から `array_empty` は組込み関数の名前です。以前のコードで同じ名前を付けた関数、定数、型パラメータは、宣言と参照先を一緒に改名してください。[読み込み先の関数を改名する例](../design/collection-transform.ja.md)も参考にしてください。

範囲コピーは対象・開始・終了を左から一度ずつ評価してから`0 <= start <= end <= length`を検査し、違反すると`array-range-out-of-bounds`で停止します。要素代入は各添字の検査を次の添字・右辺より先に行います。

`array_append` は元の配列、追加する値の順に一度ずつ評価します。結果の長さを検査して領域を確保し、元の要素を先頭から順に、最後に追加する値をコピーします。入れ子の配列も独立します。`values = array_append(values, item);` は結果を作り終えてから `values` を更新します。コピー中に配列の割当上限を超えると、診断は呼出し式の位置を示します。

`array_repeat::<T>(value, count)` は値、個数の順に 1 回ずつ評価してから、個数が非負か検査します。負なら `array-length-out-of-range` です。0 個でも両式を評価し、一時値を解放してから空配列を返します。複数個なら各要素内の動的配列も独立します。

`import "std:bytes" as scan;` で借りたバイト列を検索できます。`scan::find(borrow data, borrow needle)` は範囲の先頭を0として最初に一致した位置を `std:option` の `Option<i64>` で返し、一致がなければ `None` です。`scan::starts_with(borrow data, borrow prefix)` は先頭の一致を `bool` で返します。空の検索語は空の入力でも位置0で一致します。

`scan::read_le(borrow data, offset, width)` は借りた範囲から下位バイト順に 1〜8 バイトを読みます。位置と幅は `i64` です。幅が不正、位置が負、または入力が足りないときは `Option<u64>` の `None` が返ります。[整数と固定長配列の変換例](../design/standard-modules.ja.md)で書込みも確認できます。

配列に確保できる要素の合計サイズを `--array-heap-limit <bytes>` で指定します。既定は 64 MiB です。文字列の上限は `--string-heap-limit` で設定します。コピー中は元の配列と新しい配列の両方が必要です。表示・長さの取得・比較は元の要素をそのまま読みます。`array_reserve(a, n)` で追加に備えて容量を予約できます。

関数には `borrow a[start .. end]` で範囲を貸します。動的配列のフィールドは [`borrow packet.body.bytes`](../../examples/dynamic_arrays/field_slice.ceru) や [`borrow rows[i].values`](../../examples/dynamic_arrays/indexed_slice.ceru) で直接読めます。添字と範囲の両端は[左から一度ずつ評価](../design/slice-parameters.ja.md)します。呼出し後も値を保持する場合は `array_copy` でコピーします。

v0.14.0 開発版では、変数からフィールド名をたどって固定長配列も関数に貸せます。[`borrow graph.edges[0 .. graph.length]`](../../examples/dynamic_arrays/borrowed_fields.ceru) なら、3 枠のうち登録中の 2 件だけを検索できます。v0.13.0 では `edges: = graph.edges;` と取り出し、`borrow edges[0 .. graph.length]` と書きます。

`const` 内の動的配列は未対応です。[実行例](../../examples/dynamic_arrays/README.md)と[所有・生成過程の設計](../design/owned-arrays.ja.md)を参照してください。

## 固定長配列

固定長配列は、同じ型の箱を決まった数だけ横に並べた値です。`[i64; 4]`は「`i64`の箱が4個ある配列」という意味です。

```cerune
values: [i64; 4] = [2, 4, 6, 8];
print(values[2]);
```

長さも型の一部です。たとえば `[i64; 3]` に代入する配列リテラルには、`i64` 型の要素を 3 件書きます。長さや要素の型に誤りがあるとコンパイラが該当箇所を示します。空の動的配列は `array_empty::<i64>()`（開発版）のように要素型を指定して作れます。

添字は`i64`で、先頭は`0`です。上の例の`values[2]`は3番目の値`6`を読み取ります。負の添字や長さ以上の添字は、Cerune VMと生成されたプログラムのどちらでも実行時に停止します。境界検査は各backendの生成物にも残るため、どこで安全を確かめているか観測できます。

配列は一つの値としてコピーされます。コピーした後で元の`mut`束縛へ新しい配列を再代入しても、先に作ったコピーは変わりません。

```cerune
mut first: [i64; 2] = [10, 20];
second: [i64; 2] = first;
first = [30, 40];
print(second[0]); // 10
```

要素型には`bool`、`i8`、`u8`、`i16`、`u16`、`i32`、`u32`、`i64`、`u64`、`f32`、`f64`、`string`、名前付きproduct type、直和型または固定長配列を使用できます。固定長配列はproduct typeのfieldにも使用できます。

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

固定長配列は直接入れ子にできます。`matrix[row][column]`では、二つの添字を順番に検査します。

```cerune
matrix: [[i64; 3]; 2] = [[1, 2, 3], [4, 5, 6]];
print(matrix[1][2]); // 6
```

固定長配列は関数のparameterと戻り値にも使えます。関数をまたぐときも配列は値としてコピーされます。

`mut`な配列では、`values[index] = value;`で一つの要素を更新できます。入れ子の配列も`matrix[row][column] = value;`のように更新できます。すべての添字は左から順に評価して、その都度境界を検査します。すべての検査に成功した後で右辺を評価し、最後に一度だけ書き込みます。途中で検査に失敗した場合、右辺は評価せず、配列も変更しません。

配列をコピーした場合、片方の要素を更新してももう片方は変わりません。要素の型は配列定義と同じでなければなりません。不変な束縛を通した更新は、配列全体への再代入と同様にエラーです。

詳しい設計と各backendでの境界検査は[固定長配列の設計](../design/fixed-arrays.ja.md)で説明します。


### 定数による型の長さ

```cerune
const COUNT: u32 = 2;
values: [i64; COUNT] = [7, 9];
same: [i64; 2] = values;
print(array_len(same)); // 2
```

長さには正の整数リテラル、整数型の定数名、`alias::COUNT`を指定します。全整数型を使えますが、値は正で`i64::MAX`以下が必要です。定数の宣言順は問いません。型の同一性は確定した長さで決まり、要素数不一致は従来どおり診断します。

計算は`const COUNT: i64 = BASE + 1;`のように定数側へ書きます。`[T; COUNT + 1]`、型内の関数呼び出し、実行時変数は未対応です。型を経由する定数の循環も診断します。公開型に同じファイルの非公開定数を使えますが、import先の定数を参照するには`pub`が必要です。

共通の資源上限は一つの複合値で10万scalar分、型計算の深さ128です。リテラル・定数名・`infer`へ同じ制限を適用します。定数の計算と型中の参照位置はIRへ残します。[評価・上限の詳細](../design/constant-array-lengths.ja.md)と[example](../../examples/constant_array_lengths.ceru)を参照してください。

### 配列の要素数

`array_len(values)`は配列を一つ受け取り、最外側の要素数を`i64`で返します。固定長`[T; N]`では`N`、動的`[T]`では実行時の長さです（動的配列はIR・VM・C・LLVM・QBE・WAT・ASM・自前Object対応）。要素型は問いません。文字列のバイト数は`byte_len`で取得します。

```cerune
matrix: [[i64; 3]; 2] = [[1, 2, 3], [4, 5, 6]];
print(array_len(matrix));    // 2
print(array_len(matrix[0])); // 3
```

引数は一度だけ評価します。`array_len(make())`の呼び出しや配列要素の評価を、長さが既知という理由で省略しません。引数の評価で停止した場合、長さを返さず元の失敗式を診断します。短絡評価では実行しない右辺を評価せず、ループ条件では条件を調べるたびに評価します。

定数式でも使用できますが、引数全体に定数式の規則が適用されます。未使用の定数でも引数内の失敗を診断し、通常の関数呼び出しは認めません。整数の結果を定数へ保存し、配列型の長さにも使えます。

同名の関数・定数・import別名は定義できません。変数と関数の名前空間は別です。引数の数・型の誤り、結果を捨てる呼び出し文は診断します。[集計の例](../../examples/array_length.ceru)・[評価順の例](../../examples/array_length_order.ceru)を参照してください。


### 固定長配列の反復

動的配列の反復もIR・VM・C・LLVM・QBE・WAT・ASM・自前Objectで同じ規則を使い、長さ0なら本体を実行しません。

```cerune
values: [i64; 3] = [4, 7, 9];
for (value: infer in values) { print(value); }
for (index: i64, mut value: infer in values) {
    value = value + index;
    print(value);
}
print(values[1]); // 7
```

固定長配列・動的配列を先頭から走査します。`in` は予約語です。v0.13.0 では `for (i:, value: in values)` のように添字と要素の `infer` をそれぞれ省略できます。`for (i: i64, value: in values)` と片方にだけ型を書くこともできます。v0.12.0 では上の例のように各 `:` の後に型名か `infer` を書きます。

添字は再代入できない `i64` です。要素の型は対象の配列から決まります。例えば `for (v: u8 in [1])` は `i64` の要素を `u8` と宣言したため型エラーになります。`u8` を使う場合は `[1u8]` と書きます。

対象式は開始時に一度、外側のスコープで評価してコピーします。本文内で元の配列を変更しても走査中の値は変わりません。要素も毎回コピーし、`mut`を付けた場合はその回のコピーだけを変更できます。束縛は本文だけで有効で、同じ本文の重複宣言、定数・import別名の隠蔽は診断します。

`continue`は次の要素へ進み、`break`・`return`は既存の意味に従います。最初に`break`しても対象全体の評価は済んでいます。対象や本文で失敗すると元の失敗式を記録して停止します。反復内の`return`だけでは、関数の全経路が値を返すと判定しません。空の動的配列では本文の実行回数は0回です。

`in borrow values` または `in borrow values[start..end]` で元の配列を読み取れます。範囲の添字は0始まりです。元の配列の更新はループの後で行います。[実行例](../../examples/dynamic_arrays/borrowed_range.ceru)

通常の反復では、Cerune IRは対象のコピー・長さ・カーソルを`$for_in_*`の内部束縛と既存の`for`で表します。対象と本文のソース位置を保ち、生成した制御式はヘッダーへ結び付けます。[設計](../design/array-iteration.ja.md)と[集計・検索の例](../../examples/array_iteration.ceru)を参照してください。

### 辞書と集合（v0.14.0 開発版）

[在庫の例](../../examples/inventory_map.ceru)では、`std:collections::map` の辞書に倉庫番号と集計値の組を保存し、`std:collections::set` の集合に番号だけを保存します。辞書の `get` で記録の有無と値を、集合の `contains` で番号の有無を調べられます。

[宣言の検索例](../../examples/symbol_keys.ceru)では、名前と行番号を持つキーから名前だけを照合します。`get_by` と `contains_by` は、最初に一致した時点で検索を終えます。`try_index_by` で名前をキーに辞書を作ると、同名の宣言は最初の登録位置に最後の値を残します。[辞書と集合](../design/collection-map-set.ja.md)では、件数の上限と比較の規則を説明しています。

`try_insert` は更新後の値を `Ok` に入れて返します。キーの件数が上限に達しても登録済みのキーは更新でき、新しいキーなら `Err` に `Full` が入ります。`remove` は残りの要素を登録順に返します。[配列の検査、コピー、使用量の例](../design/collection-map-set.ja.md)で、上限を変えて実行結果を確かめられます。

`std:collections::hash` の[ハッシュ表](../design/collection-hash.ja.md)は、何度も照合するキーに向いています。`try_index_by` は辞書 `HashMap<K, V>`、`try_collect` は集合 `HashSet<K>` を作ります。`KeyOps<K>` でハッシュ値の求め方とキーの一致条件を指定します。登録順は最初に現れた順です。同じキーに対応する値は最後の行で更新します。

### 配列を待ち行列に使う

[`std:collections::fifo`](../../src/standard/collections_fifo.ceru) を使うと、固定長配列や動的配列の一部に値を入れ、入れた順に取り出せます。次の例は `slots[1..3]` の 2 要素を使います。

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

`Ready` の `index` は渡した範囲の先頭を 0 と数えます。ここでは `put` も `take` も 0 なので、元の配列では `slots[1]` を読み書きします。呼び出すたびに同じ範囲と最新の `q` を渡し、読み書きが成功してから `q` を `next` の値で更新します。

| 関数 | 戻り値 |
| --- | --- |
| `start<T>(borrow slots: [T]) -> Cursor` | `head`（先頭の位置）と `len`（件数）は 0、`capacity`（容量）は渡した範囲の長さ。3 項目とも `i64` |
| `plan_push<T>(borrow slots: [T], c: Cursor) -> Push` | `Push::Ready` は書く位置 `index` と追加後の状態 `next` を返す。満杯なら `Push::Full` |
| `plan_pop<T>(borrow slots: [T], c: Cursor) -> Pop` | `Pop::Ready` は最も古い値の位置 `index` と取り出した後の状態 `next` を返す。空なら `Pop::Empty` |

両方の操作で、まず `capacity` が今回の範囲の長さと一致し、`0 ≤ len ≤ capacity` であることを確かめます。容量が正なら `0 ≤ head < capacity`、容量が 0 なら `head = 0` が有効です。条件を満たさない場合は `Push::Invalid` または `Pop::Invalid` が返ります。長さ 0 の範囲で `start` を呼ぶと 3 項目とも 0 になり、追加には `Push::Full`、取り出しには `Pop::Empty` が返ります。

### 両端キューの操作

開発版の [`std:collections::deque`](../../src/standard/collections_deque.ceru) は、[待ち行列](#配列を待ち行列に使う)の `Cursor`、`Push`、`Pop` に同じ名前で型の別名を付けています。`start(borrow slots)` は同じ初期値を返します。どの操作にも同じ範囲と最新のカーソルを渡します。

| 関数 | `Ready.index` が示す枠 | `Ready.next` の先頭と件数 |
| --- | --- | --- |
| `plan_push_front(borrow slots, c)` | 先頭の一つ前に書く | その枠を先頭にして 1 件増やす |
| `plan_push_back(borrow slots, c)` | 末尾の次に書く。空なら `c.head` | 先頭を保ち 1 件増やす |
| `plan_pop_front(borrow slots, c)` | 先頭を読む | 先頭を一つ進めて 1 件減らす |
| `plan_pop_back(borrow slots, c)` | 末尾を読む | 先頭を保ち 1 件減らす |

添字は両端で折り返します。各関数は一定回数の計算で読み書きする枠を決め、配列とカーソルを元の状態に保ちます。範囲の長さやカーソルに矛盾があれば `Invalid`、有効な状態で満杯なら追加時に `Full`、空なら取り出し時に `Empty` が返ります。

[仕事の例](../design/standard-library.ja.md#両端キュー)のように、呼び出し側で `index` の枠を読み書きし、成功後に `next` を代入します。たとえば動的配列を含む仕事を入れると、本文のコピーに必要な容量を代入時に検査します。上限を超えると、その代入の位置で停止します。

### ビット集合の操作

開発版の [`std:collections::bitset`](../../src/standard/collections_bitset.ceru) は、`0` 以上 `size` 未満の整数を扱います。呼び出し側で必要な個数の `u64` を用意し、空の集合から始めるときは各要素を 0 にします。`size` と番号 `bit` は `i64` です。`Option` は `std:option` の型です。

| 関数 | 戻り値 |
| --- | --- |
| `word_count(size)` | `size` を 64 で割って切り上げた個数を `Option<i64>` で返す。0 には `Some { value: 0 }`、負の値には `None` |
| `contains(borrow words, size, bit)` | 登録済みなら `Some { value: true }`、未登録なら `Some { value: false }`、指定が不正なら `None` |
| `plan_insert(borrow words, size, bit)` | 指定したビットを 1 にしたときの `Edit` |
| `plan_remove(borrow words, size, bit)` | 指定したビットを 0 にしたときの `Edit` |

`words` は必要な個数と同じ長さの配列またはスライスです。長さが異なるときや番号が範囲外のときは、読み出す前に検査を終え、更新には `Edit::Invalid` を返します。

`Edit::Ready { index, value, changed }` の `index` は渡した範囲の先頭から数えた添字 `bit / 64`、`value` は下から `bit % 64` 番目のビットだけを指定どおりにした `u64` です。ほかのビットは末尾の余りも含めて保ちます。重複登録と未登録の番号の削除では `changed` が `false` になります。

[訪問済みの番号を記録する例](../design/standard-library.ja.md#ビット集合)のように、更新が必要なときに呼び出し側で `words[index] = value;` を実行します。変更のたびに最新の値を使って次の操作を求めます。各関数の計算時間と作業領域は番号の個数によらず一定です。

### Arena と型付きの番号

開発版の [`std:collections::arena`](../../src/standard/collections_arena.ceru) は、配列に並べた要素を `Id<T>` で指定するためのモジュールです。たとえば、基本ブロックの配列に `Id<Block>` を渡せば、分岐先を番号でたどれます。`Id<Value>` を渡すと、型検査で引数の位置が示されます。

`Id<T>` は `index: i64` を持つレコードです。各関数は `nodes` として、要素型が `T` の配列またはスライスを借ります。番号 0 は渡した範囲の先頭です。`Option` は `std:option` の型です。

| 操作 | 結果 |
| --- | --- |
| `next_id(borrow nodes)` | 現在の長さを `index` に持つ `Id<T>`。次に末尾への追加が成功すると、その要素を指す |
| `id_at(borrow nodes, index)` | `0 <= index` かつ `index < array_len(nodes)` なら `Some` に番号を入れた `Option<Id<T>>`。範囲外なら `None` |
| `contains(borrow nodes, id)` | `id.index` が範囲内なら `true`。要素の値をコピーせずに検査できる |
| `get(borrow nodes, id)` | 範囲内なら指定した要素の値を `Some` で返し、範囲外なら `None` を返す。戻り値は `Option<T>` |

同じ配列の末尾に追加したり、`array_reserve` で容量を増やしたりしても、既存の要素の番号は保たれます。`array_try_push` が `false` を返したら、長さと次の番号はそのままです。[ループを作る例](../design/standard-library.ja.md#arena-と基本ブロックの番号)では、追加が成功したことを確認してから新しい番号を使います。

番号が表すのは要素の型と位置です。同じ要素型の配列が二つある場合、どちらを渡したかで読む値が決まります。並べ替えや途中の削除で位置が変わったときは、保存していた行き先も更新します。

番号の作成と範囲検査は一定時間で済みます。`get` は [`std:collections::get`](../../src/standard/collections.ceru) を呼び、要素を値として返します。入れ子の動的配列もコピーするため、要素の大きさに応じて時間と領域を使います。

## 直和型とmatch

`n: i64 = decimal(text)?;` は `Ok` の中身を `n` に束縛します。`Err` ならその場で関数から返します。`Option` では `Some` と `None` に対応します。[宣言末尾の `?` と実行例](../design/error-handling.ja.md)

ブロック内で `binding-else` を使うと、指定した種類の値からフィールドを取り出せます。たとえば `num::ParseI64::Value { value: n } = num::parse_i64(text) else { continue; };` は、数値を読めた行に限って後続の文で `n` を使えます。先頭の `let` は任意です。種類が違うときは `else` の全経路で `return`、ループ内では `break` や `continue` で抜けます。

パターンの直後には `=` を書きます。公開版 v0.13.0 では `else { continue; };` のように `};` で閉じます。v0.14.0 開発版では `else:` の次の行から `continue;` などを字下げして書くこともできます。字下げを戻した位置で宣言が終わり、外側の `;` は省きます。[実行例と分岐の記録](../design/error-handling.ja.md#binding-else-で数字の行だけを合計する)

| 書き方 | 読み方 |
| --- | --- |
| `n: = expr;` | 新しい名前に値を束縛し、右辺から型を決める |
| `E::A { x: n } = expr else { return; };` | パターンに一致したらフィールド `x` を新しい名前 `n` に束縛する。型はフィールドの宣言から決まる |
| `n = expr;`、`items[i] = expr;` | 既存の変数や配列要素を更新する |

`enum Lookup { Found { text: string }, Missing }`は、値を持つ選択肢と値を持たない選択肢を定義します。構築は`Lookup::Found { text: "空" }`、`Lookup::Missing {}`です。型は名前で区別し、変数・引数・戻り値・配列・構造体・定数に使えます。

```cerune
enum Lookup { Found { text: string }, Missing }
value: Lookup = Lookup::Found { text: "空" };
match value {
    Lookup::Found { text: text } => { print(text); },
    Lookup::Missing {} => { print("未登録"); },
}
```

`match`は文・式に使えます。対象を一度だけ評価してコピーし、ソース順に分岐を調べます。パターンの後に`if 条件`を付けると、タグが一致した場合だけ`bool`の条件を評価し、偽なら次へ進みます。各選択肢にガードなし分岐が必要で、その後に同じ選択肢の分岐は書けません。選んだ本文・結果だけを評価します。フィールドの値は `field: name` で受け取り、タプルなら `field: (a, b)` で各要素に名前を付けられます。各名前は分岐内で使える不変の値です。使わない値には `_` を書けます。構築式を対象へ直接書くときは括弧で囲みます。構築のフィールドはソース順に評価します。コピー後の再代入は他の値に影響しません。

`enum`・`match`は予約語です。`pub enum`は全選択肢とフィールドを公開し、import側では`alias::Enum::Variant`を使います。enumのフィールドには既定値を書けません。再帰的な値型、直接フィールド参照、構造体更新式、全体ワイルドカード、入れ子パターンは未対応です。全体の表示・等値比較は[複合値の規則](../design/aggregate-values.ja.md)に従います。`return`・`break`・`continue`は通常の関数・ループへ作用します。実行時停止の捕捉は行いません。[設計と表現](../design/sum-types.ja.md)、[example](../../examples/sum_lookup.ceru)を参照してください。

文の分岐は`=> { 文... }`、式の分岐は`=> 式`です。全結果の型を揃え、期待型があれば各分岐へ伝えます。期待型がなければ最初の結果で型を決めます。暗黙の変換やブロック式は追加しません。束縛はガードとその分岐だけで有効です。

```cerune
label: string = match value {
    Lookup::Found { text: text } if byte_len(text) > 0 => text,
    Lookup::Found { text: _ } => "空欄",
    Lookup::Missing {} => "未登録",
};
```

## コンパイル時定数

`const LIMIT: u64 = 64 * 2;`は、型付きの式をコンパイル時に評価します。ファイル直下で宣言し、関数や既定値からも参照できます。前方参照は可能ですが、循環と128段を超える依存は診断します。

数値、真偽値、文字列、固定長配列、タプル、`type` や `enum` の値を扱えます。`match` 式と `if` 式は選んだ結果式だけを評価します。`&&` と `||` は短絡評価します。実行時変数の参照や通常の関数呼び出しは、評価を飛ばす箇所でもエラーになります。コンパイラは未使用の定数も型検査・評価し、失敗した式の位置を報告します。

定数はファイル直下で宣言し、宣言時に値を決めます。同じファイルのローカル変数には定数と異なる名前を付けます。`pub const` で公開すると、利用側から `alias::LIMIT` と参照できます。整数定数は配列の長さにも使えます。[定数の計算方法](../design/constants.ja.md)と[実行例](../../examples/constants.ceru)も参照してください。

### 定数の計算に関数を使う

```cerune
const fn blocks(n: i64) -> i64 {
    return n / 4 + if n % 4 == 0 { 0 } else { 1 };
}
const COUNT: i64 = blocks(9);
data: [i64; COUNT] = [10, 20, 30];
print(blocks(9) == COUNT);
```

`const fn` を定数の初期式から呼ぶと、コンパイラが引数を左から評価し、関数の戻り値を求めます。上の例では `COUNT` が 3 に決まり、3 要素の配列を宣言できます。最後の行では実行時にも同じ関数を呼び、`true` を表示します。ほかのファイルに公開するときは `pub const fn` を使います。

`blocks` の引数には、[列挙値から `match` で取り出した整数](../design/owned-routes.ja.md#選んだ整数を定数関数に渡す)も使えます。

引数、戻り値、ローカル変数には整数、浮動小数点数、`bool`、`string` を使えます。これらを組み合わせた固定長配列、`type` で宣言したレコード、`enum` で宣言した列挙値も使えます。関数内では計算、ローカル変数への代入、条件分岐、反復、ほかの `const fn` の呼び出しができます。コンパイラはすべての分岐を調べ、入出力や外部関数の呼び出し、定数や関数をたどって元の宣言に戻る循環を報告します。

次の例では `concat` で観測所名と観測項目をつなぎ、2 個のパケット名を作ります。

```cerune
const fn packet_label(kind: string) -> string {
    return concat("東京\0", kind);
}
const LABELS: [string; 2] = [packet_label("気温"), packet_label("風")];
print(byte_len(LABELS[1])); // 10
print(LABELS[1] == "東京\0風"); // true
```

`byte_len` は「東京」の 6 バイト、NUL の 1 バイト、「風」の 3 バイトを数えます。`==` と `!=` は NUL の後も含めて文字列のバイト列を比べます。[パケット名の実行例](../../experiments/images/packet_labels.ceru)では、`[string; 2]` を受け取って返す定数関数で、配列をコピーしてから各要素を書き換えます。

[気温の記録例](../../experiments/images/packet_record.ceru)では、`const fn next_packet(previous: Packet, temperature: i64) -> Packet` が前回のパケットと新しい気温を受け取ります。`previous.readings` で配列を読み、直近 2 回の気温を入れた新しい `Packet` を返します。

[パケットの受信例](../../experiments/images/packet_status.ceru)では、8 バイトのうち 5 バイトが届くと `packet_status(5)` が `PacketStatus::Need { bytes: 3 }` を返します。`missing_bytes` はこの列挙値を受け取り、`match` 式の `PacketStatus::Need { bytes: n } => n` で 3 を取り出します。`n` はこの分岐のガードと結果式で使えます。

レコードの各フィールドと、列挙型のすべての選択肢が持つフィールドには、`const fn` の引数に使える型を指定します。タプルや動的配列を扱う処理は通常の `fn` に書きます。

`const fn` を呼ぶ初期化式では、呼び出し先を含めて定数 1 個につき最大 100,000 命令を実行できます。レコードや列挙値のフィールドと固定長配列の要素は、入れ子の分も含めて 1 つの値につき合計 100,000 個までです。定数関数とその補助関数が作成・コピーするフィールド数は、初期化式全体で 100,000 個までです。列挙値ではタグと全選択肢のフィールドを数えます。`PacketStatus::Complete {}` でも、タグと 0 で初期化した `bytes` の 2 個です。

定数関数内で `concat` が作る文字列の累計と、最終的な定数に含まれる文字列の合計は、それぞれ 64 MiB までです。`emit-ir` で計算結果と命令数を確認できます。[送信長の計算例](../../examples/packet_sizes.ceru)と[命令、フィールド、バイトの数え方](../design/constants.ja.md#評価にかかる処理量と停止位置)も参照してください。

### 標準モジュールの定数

たとえば、予約の時刻を分で扱うアプリでは、1 時間 30 分を 90 分として計算できます。

```cerune
import "std:time::units" as units;

const SESSION_MINUTES: i64 = units::MINUTES_PER_HOUR + 30;
print(SESSION_MINUTES);
```

単一ファイルでもプロジェクトでも同じ `pub const` を参照できます。表の値は対象 OS や CPU によらず、コンパイル時に決まります。定数の利用に時計や外部ホストへの接続は不要です。

| import 名 | 公開名 | 型と値 |
| --- | --- | --- |
| `std:num::limits` | `I8_`, `U8_`, `I16_`, `U16_`, `I32_`, `U32_`, `I64_`, `U64_` に `MIN`, `MAX`, `BITS` を付ける | 幅 n ビットの符号付き整数は −2ⁿ⁻¹ から 2ⁿ⁻¹−1、符号なしは 0 から 2ⁿ−1。上下限はその整数型、幅は `i64`。例として `U8_MAX` は `255u8`、`U8_BITS` は `8i64` |
| `std:num::float::limits` | `F32_`, `F64_` に `BITS`, `MANTISSA_DIGITS` を付ける | どちらも `i64`。ビット幅は順に 32、64、先頭の暗黙の 1 を含む仮数の精度は 24、53 ビット |
| `std:num::float::limits` | `F32_`, `F64_` に `MIN`, `MAX`, `MIN_POSITIVE`, `MIN_SUBNORMAL`, `EPSILON`, `INFINITY`, `NEG_INFINITY`, `NAN` を付ける | それぞれ `f32`、`f64`。有限値の下限と上限、最小の正の正規数と非正規数、1 から次に大きな数までの差、正と負の無限大、NaN |
| `std:math::constants` | `F32_`, `F64_` に `PI`, `TAU`, `E`, `SQRT_2` を付ける | π、2π、自然対数の底、√2。各十進リテラルを `f32` または `f64` に丸めた値 |
| `std:time::units` | `SECONDS_PER_MINUTE`, `MINUTES_PER_HOUR`, `SECONDS_PER_HOUR`, `MILLISECONDS_PER_MINUTE` | `i64` で順に 60、60、3,600、60,000 |
| `std:time::units` | `MILLISECONDS_PER_SECOND`, `MICROSECONDS_PER_SECOND`, `NANOSECONDS_PER_SECOND` | `i64` で順に 1,000、1,000,000、1,000,000,000 |
| `std:time::units` | `MICROSECONDS_PER_MILLISECOND`, `NANOSECONDS_PER_MICROSECOND`, `NANOSECONDS_PER_MILLISECOND` | `i64` で順に 1,000、1,000、1,000,000 |
| `std:bytes::units` | `BITS_PER_BYTE`, `BYTES_PER_KIB`, `BYTES_PER_MIB`, `BYTES_PER_GIB` | `i64` で順に 8、2¹⁰、2²⁰、2³⁰ |
| `std:ascii` | `NUL`, `TAB`, `LF`, `CR`, `SPACE`, `ZERO`, `NINE`, `MINUS` | `u8` で順に 0、9、10、13、32、48、57、45。例えば `ZERO` は文字 `0` のバイト値 |

`F32_EPSILON` は 2⁻²³、`F64_EPSILON` は 2⁻⁵² です。NaN の判定には `x != x` を使います。NaN のペイロードは保証の対象外です。

時間の換算には負の差も扱える `i64` を使います。`monotonic_ns()` から求めた `u64` の差をミリ秒に直す例は `elapsed / u64(units::NANOSECONDS_PER_MILLISECOND)` です。日付や時差の扱いはアプリが決めます。

[IR・VM ファイルに保存](../design/owned-routes.ja.md)するときは、読み込んだ定数宣言をすべて検査します。整数と浮動小数点数の両方を保存できます。[秒針の角度を計算する例](../../examples/standard_constants.ceru)は `std:num::float::limits` のビット数と `std:math::constants` の円周率を使い、読込み後にも `30`、`half turn`、`480` の順に表示します。

## モジュールと公開範囲

```cerune
import "values.ceru" as values;
item: values::Reading = values::reading(7);
print(item.amount);
```

別ファイルの型・関数・定数を`別名::名前`で使います。importは定義・文より前に置きます。定義は既定でファイル内だけに公開し、外部へ出すものに`pub fn`・`pub type`・`pub enum`・`pub const`を付けます。公開型は全フィールドを公開します。公開関数の引数・戻り値と公開型のフィールドには、非公開型を含めません。

読み込まれるファイルのトップレベルにはimport・型・関数・定数だけを許します。importしただけで初期化処理は走りません。依存側の`main`も自動実行しません。相対`.ceru`パスは宣言元のディレクトリ基準で、`/`を区切りに使います。循環、非公開参照、別名の重複や定義・変数との衝突は診断します。`import`・`as`・`pub`・`const`は予約語です。

`pub import "readings.ceru" as readings;` で別名を公開すると、利用側は `api::readings::state` のように公開定義を参照できます。ワイルドカード、外部変数、可変なモジュール状態は未対応です。[規則と読み込みの上限](../design/modules.ja.md)、[動作するexample](../../examples/modules/README.md)を参照してください。

### 仮想標準モジュールの行入力

`import "std:io" as io;`で同梱標準モジュールを明示し、`io::read_line(max_bytes)`を呼びます。結果は通常のenum `io::ReadLine::Line { text: string }`／`io::ReadLine::End {}`です。LF・CRLFを保持し、空行とEOFを区別します。上限は改行を含む1〜2147483647バイトです。読取り・UTF-8・上限・予算などの異常は診断して停止します。

現在はHIR・MIR・SSA・VMのRust入力接続APIで利用できます。[CLI・生成C・LLVM・QBE・Nativeの実stdin](../design/stdin-connections.ja.md)も利用できます。[WATの版付きhost接続](../design/wat-input-host.ja.md)も実装済みです。**Windows console入力は未対応です。** 標準モジュールはファイルや環境変数から探さず、本文・型・出自をemit-sources等で確認できます。[解決規則と実行例](../design/standard-modules.ja.md)・[消費数と失敗の契約](../design/line-input.ja.md)を参照してください。

### 10進文字列から浮動小数点数を読む

`std:num::float` を import して `parse_f32(text)` または `parse_f64(text)` を使います。符号、小数点、指数を記述できます。指定した型で最も近い値を選び、ちょうど中間なら仮数の末尾ビットが 0 の値へ丸めます。結果は `Value`、`InvalidFormat`、`OutOfRange` のいずれかです。[書式と実行例](../design/float-parsing.ja.md)

`parse_f32_in(text, start, end)` と `parse_f64_in(text, start, end)` は文字列の一部を浮動小数点数に変換します。`start` と `end` は元の文字列の先頭から数えた `i64` のバイト位置です。`start` を含み `end` を除く範囲に同じ書式と丸め方を適用します。空、逆順、範囲外、UTF-8 の文字の途中で切れた入力は `InvalidFormat` です。

### 明示的な整数読取り

`num::parse_u64(text)` は `num::ParseU64` を返します。`Value { value: u64 }` の上限は 18446744073709551615 です。`-0` は 0、負の非ゼロ値は `OutOfRange {}`、数字の後の不正な文字は `InvalidFormat {}` になります。

8・16・32ビット整数は `parse_i8`、`parse_u8`、`parse_i16`、`parse_u16`、`parse_i32`、`parse_u32` で読み取れます。たとえば `parse_u8("255")` は `Value { value: 255u8 }`、`parse_u8("256")` は `OutOfRange {}` を返します。

`import "std:num" as num;`で`num::parse_i64(text: string) -> num::ParseI64`を使えます。結果は`Value { value: i64 }`・`InvalidFormat {}`・`OutOfRange {}`です。ASCIIの`-?[0-9]+`だけを全文検査し、その後i64の範囲を検査します。先頭0を許し、`-0`は0です。`+`、空白、改行、NUL、全角数字などは受理せず、入力を変更・正規化しません。

`import "std:num::range" as field;` を使うと、`field::parse_i64(text, start, end)` と `field::parse_u64(text, start, end)` で UTF-8 のバイト位置 `start` から `end` の手前までを読み取れます。空欄や不正な範囲の結果は `InvalidFormat` です。

全既存経路に対応します。判定処理は同梱のCeruneソースで、生成過程も観測できます。[詳細契約](../design/integer-parsing.ja.md)・[基本例](../../examples/integer_parsing/README.md)を参照してください。

### 整数を文字列に変換する

`std:num::format` で整数を `string` に変換できます。整数の型と表示したい進数に合わせて関数を選びます。

| 関数 | 表記 | 引数 | 戻り値 |
| --- | --- | --- | --- |
| `decimal_i64(value: i64) -> string` | 符号付き 10 進数 | `-64` | `"-64"` |
| `decimal_u64(value: u64) -> string` | 符号なし 10 進数 | `6896u64` | `"6896"` |
| `hex_u64(value: u64) -> string` | 小文字の 16 進数 | `6896u64` | `"1af0"` |

どの関数も必要な桁だけを使い、0 には `"0"` を返します。`decimal_i64` は負の値にだけ `-` を付けます。16 進数を `0x1af0` と表示するには、`concat` で `"0x"` を先頭に付けます。

```cerune
import "std:num::format" as fmt;

offset: u64 = 6896;
print(concat("0x", fmt::hex_u64(offset)));
```

[コードの大きさを報告する例](../../examples/integer_format.ceru)では、実行ファイル内のコードの開始位置を 16 進数で表示します。同じ行に、バイト数と前回からの増減を 10 進数で表示します。

先頭に `0` を付けて桁をそろえるときは、次の 3 関数を使います。第 2 引数 `min_digits: i64` は数字だけを数えた最小桁数で、0 から 20 まで指定できます。戻り値は `Option<string>` です。

| 関数 | 呼出し例 | 戻り値 |
| --- | --- | --- |
| `decimal_i64_padded(value: i64, min_digits: i64)` | `fmt::decimal_i64_padded(-3, 3)` | `Some{value: "-003"}` |
| `decimal_u64_padded(value: u64, min_digits: i64)` | `fmt::decimal_u64_padded(7u64, 4)` | `Some{value: "0007"}` |
| `hex_u64_padded(value: u64, min_digits: i64)` | `fmt::hex_u64_padded(10u64, 2)` | `Some{value: "0a"}` |

`min_digits` が 0 なら必要な桁だけを使います。値の桁数が指定を超えてもすべての桁を保つので、`fmt::hex_u64_padded(6896u64, 2)` は `Some{value: "1af0"}` です。最小桁数が負の値や 21 以上なら `None` が返ります。[パケットのログ](../../examples/packet_log.ceru)では `?` で各結果から文字列を取り出し、`None` のときは呼び出し元に伝えます。

### 文字列のバイト読出しと厳密UTF-8復元

`import "std:string" as str;`で文字列のバイト操作と厳密なUTF-8復元を使えます。バイト読出しは`str::byte_at(text: string, index: i64) -> u8`と`str::byte_at_i64(text: string, index: i64) -> i64`を提供し、範囲外の添字は共通の実行時検査で停止します。範囲外を値として受け取る場合は`str::try_byte_at(text: string, index: i64) -> str::ByteAt`（`Byte { value: u8 }`／`OutOfBounds {}`）を使い、全バイトを配列へ展開する場合は`str::to_bytes(text: string) -> [u8]`を使います。

[UTF-8 とバイト列](../design/strings.ja.md)の変換には `std:string` を使います。

| 操作 | 動的配列全体 | 固定配列・動的配列の一部 | 結果 |
| --- | --- | --- | --- |
| 検査 | `str::validate_utf8_offset(bytes)` | `str::validate_utf8_slice(borrow bytes[i..j])` | 正しければ `-1`、誤りがあれば最初の不正な列の開始位置を `i64` で返す |
| 変換 | `str::try_from_utf8(bytes)` | `str::try_from_utf8_slice(borrow bytes[i..j])` | `str::FromUtf8` の `Ok { text: string }` または `Invalid { offset: i64 }` |
| 不正な入力で停止する変換 | `str::from_utf8(bytes)` | — | `string` |

位置は渡した範囲の先頭を 0 とするバイト数です。空の範囲は正しい UTF-8 です。RFC 3629 に従い、過長符号化、UTF-16 サロゲート、`U+10FFFF` を超える値、途中で切れた文字、不正な継続バイトを検出します。途中の NUL も保持します。生成した文字列が文字列ヒープの上限を超えると、その変換位置で実行が停止します。

### プログラム引数

`import "std:env" as env;`で`env::arg_count() -> i64`と`env::arg(index: i64) -> env::Argument`を使えます。結果は`Value { text: string }`／`Missing {}`です。空文字はValue、0以上の範囲外はMissing、負添字は位置付き診断で停止します。文字列の内容を正規化・再分割しません。

HIR・MIR・SSA・VM・CLI・生成C・LLVM・QBE・WAT・Nativeに対応しています。CLIの最初の`--`以後をプログラム引数とし、実行ファイル名やソース名を含めません。既定上限は4096件・UTF-8合計1048576バイトで、区切り前の`--argument-count-limit`／`--argument-byte-limit`で変更できます。不正Unicode・NUL・上限超過は起動準備で停止します。取得文字列には別途文字列ヒープ上限を適用します。

既存の埋込みAPIは暗黙にOS引数を読まず、引数取得時に未設定を診断します。`run_with_arguments`等で明示注入してください。[契約](../design/dogfooding-inputs.ja.md)・[実行例](../../examples/arguments/README.md)を参照してください。

### ファイルの読取りと新規保存

`import "std:fs" as fs;`で`fs::read_text(name, max_bytes) -> string`と`fs::write_new(name, text, max_bytes) -> void`を使えます。UTF-8全文の上限は0〜2147483647バイトで、既存ファイルを上書きしません。内容のNUL・CR/LF・結合文字を保持し、異常は位置付き診断で停止します。

バイナリファイルには `import "std:fs::bytes" as fs;` を使います。`fs::read_bytes(name, max_bytes)` は `[u8]` を返し、`fs::write_bytes_new(name, bytes, max_bytes)` は全バイトを新規保存します。HIR・MIR・SSA・VM、Windows/Linux の生成C、Windows/Linux x86-64 の LLVM・QBE・Native、ファイルホストを接続した WAT で実行できます。[ELF ヘッダを読む例](../../examples/files/README.md)

**HIR・MIR・SSA・VMで、Rust APIの明示接続またはWindows/LinuxのCLI `--file-root <directory>`を使います。生成C・LLVM・QBE・NativeもWindows/Linuxで対応します。WATは版付きhost経由で対応し、Windows/Linuxの[実OS参照host](../../experiments/wat_host/README.md)も利用できます。** 接続未設定は`unconfigured`で停止します。[契約と接続API](../design/file-io.ja.md)・[実行例](../../examples/files/README.md)を参照してください。

## 関数とプログラムの開始位置

`fn` は、名前を付けて処理を定義します。引数と戻り値には型を明記します。

```cerune
fn add(left: i64, right: i64) -> i64 {
    return left + right;
}

answer: i64 = add(20, 22);
```

値を返す関数をブロックで書くときは、`return 式;` で戻り値を指定します。コンパイラは、どの経路を通っても値を返すことを確認します。ブロックの末尾に式を書くだけでは、戻り値を指定したことになりません。

v0.14.0 開発版では、名前付き関数の本体が `return 式;` の一文なら、上の例を `fn add(left: i64, right: i64) -> i64 => left + right;` と書けます。どちらも呼び出すたびに和を 1 回計算します。`const fn` でも同じ表記を使えます。無名関数の本体は波括弧で囲みます。

値を返さない関数は `-> void` と書きます。ブロックの最後まで進むか、`return;` で途中終了できます。値を返す関数の呼び出し結果は式として使い、`void` 関数は文として呼び出します。

```cerune
fn show(value: i64) -> void {
    print(value);
}

show(answer);
```

関数名はファイル全体で解決するため、定義より前から呼び出せます。引数と関数内の束縛は、その関数の中だけで使えます。トップレベルで実行時に決まる値を関数で使うときは、引数で渡します。

トップレベルに実行文があるときは、コンパイラがプログラムの開始位置を用意します。開始位置を自分で決めるときは `fn main() -> void` を定義し、実行文は関数の中に書きます。`main` は引数を取りません。

引数と戻り値には、数値、`bool`、`string`、ユーザー定義型、固定長配列、動的配列、関数値を使えます。値で渡した配列の要素を変更しても、呼出し元の値は保たれます。引数の個数は言語仕様で制限していません。

自分自身を呼ぶ再帰と、複数の関数が互いを呼ぶ再帰を使えます。CLI の呼出し深さは既定で128段、指定範囲は1〜128段です。大きな局所変数があると、指定した深さに達する前にスタックを使い切る場合があります。

Cerune IRとbytecodeでは、関数ID、parameterの束縛ID、呼び出し、戻り値を観測できます。各backendの成果物では、これらが関数シンボル、引数、ローカル領域、ABI上のレジスタやメモリへ変わった結果を観測できます。詳細は[関数の設計](../design/functions.ja.md)を参照してください。

### 値を先に書いて関数を呼ぶ

`x.shift(2)` は `shift(x, 2)` を左から読める書き方です。次の例はどちらも `10` を表示します。

```cerune
fn shift(x: i64, dx: i64) -> i64:
    return x + dx;

print(shift(shift(5, 2), 3));
print(5.shift(2).shift(3));
```

`x` を一度評価して第1引数に渡し、続く引数を左から評価します。途中で停止したら、そこまでの出力と停止した式の位置が残ります。名前の検索先は通常の呼出しと同じです。

| 書き方 | 読み方 |
| --- | --- |
| `item.count` | フィールド `count` を読む |
| `item.count()` | 関数 `count(item)` を呼ぶ |
| `name.text::scalar_count()` | `import "std:string" as text;` の後で `text::scalar_count(name)` を呼ぶ |
| `n.echo::<i64>()` | 型引数を指定して `echo::<i64>(n)` を呼ぶ |

借用が必要なときは `head(borrow values)` と書きます。関数を格納したフィールドを呼ぶときは `invoke(item.action, n)` を使います。文の先頭で `if` や `match` が値を返すときは式を丸括弧で囲みます。例えば `(if ok { 1 } else { 0 }).show();` です。

[点を動かす例](../../examples/point_path.ceru)では、入れ子の関数呼出しとドットを使った呼出しの結果を比較できます。Rust から `parser::SourceSyntax.receiver_calls` を読むと、各呼出し全体、最初の値、関数名の範囲が分かります。

### 関数を値として渡す

`fn even` と書くと、数が偶数かを調べる関数を後で呼べるように保存できます。型は `fn(i64) -> bool` です。

```cerune
fn even(n: i64) -> bool {
    return n % 2 == 0;
}

keep: fn(i64) -> bool = fn even;
print(invoke(keep, 8));
```

[同じ配列を二つの条件で数える例](../../examples/count_matching.ceru)では、`choose` が返した関数を `count` に渡します。

```text
[-4, -2, 0, 1, 2]
    ├── choose(false) → fn even     → -4, -2, 0, 2 → 4 件
    └── choose(true)  → fn positive →         1, 2 → 2 件
```

- `invoke(f, a, b)` は `f`、`a`、`b` を左から一度ずつ評価し、選んだ関数だけを呼びます。同名の関数を宣言したモジュールでは、その宣言が優先されます。
- 引数と戻り値には数値、`bool`、`string` を使えます。タプル、レコード、列挙値も値で渡せます。引数は0個でもよく、戻り値のない関数には `void` を指定します。型が一致する関数値は、コピー、配列への格納、`mut` 変数への再代入ができます。
- v0.14.0 開発版では、`fn column::<u8, 4>` のように[型と長さをすべて指定して関数を渡せます](../design/generic-functions.ja.md#型と長さを指定した関数値)。`fn column` だけでは列数が決まらないため、関数値を作る式に指定が必要です。
- v0.14.0 開発版では、名前付き関数も無名関数も、`fn(borrow Batch, i64) -> i64` のように借用と値渡しを組み合わせられます。`invoke(f, borrow batch, 2)` と書くと、呼び出しの間だけ `batch` を読めます。`fn(borrow [i64]) -> i64` なら `invoke(f, borrow weights[1..3])` で指定した範囲を渡せます。借用の有無も関数の型の一部です。
- `fn(borrow [[i64; 2]]) -> i64` は、各行に整数が 2 個ある配列から、指定した範囲の行を読みます。行の長さは同じ値の定数でも指定できます。行ごとに長さが変わる動的配列なら `fn(borrow [[i64]]) -> i64` と書きます。関数値を要素に持つ配列を借りるときは、受け取る関数を名前で直接呼びます。
- v0.13.0 の関数値は値引数を取ります。外部関数の呼び出しは Cerune の関数に書いて、その関数を渡します。`main` は実行開始時の入口です。
- `fn((u8, bool)) -> bool` に `invoke(f, (7, true))` と渡すと、`7` は `u8` になります。レコードと列挙値は宣言した型と型引数まで照合します。配列を含む値の受渡しには通常の関数と同じコピー規則が適用されます。
- モジュールの外からは `fn filters::even` のように公開名を使います。

開発版の[荷物を選ぶ例](../design/collection-transform.ja.md)では、`filter`、`any`、`all` に同じ判定関数を渡します。`any` は最初の `true`、`all` は最初の `false` で判定を終えます。

開発版の `equal_range_by` は名前順に並んだレコードから、指定した名前に一致する範囲を探せます。[レコードと検索キーを比べる関数](../design/ordered-lookup.ja.md)を渡します。

#### 元の配列を保ったまま添字を並べる

`std:collections::sort` にある `stable_indices_by<T>(borrow items: [T], less: fn(T, T) -> bool) -> [i64]` は、要素を読む順番を添字の配列で返します。比較関数 `less(a, b)` は、`a` が `b` より先に並ぶときだけ `true` を返すように書きます。どちらを先に渡しても `false` になる要素は、入力に現れた順に並びます。これを安定ソートと呼びます。比較には一貫した順序を使います。たとえば、同じ名前なら何度比べても `false`、`a` が `b` より先で `b` が `c` より先なら `a` は `c` より先です。

```cerune
import "std:collections::sort" as sort;
import "std:string::order" as order;

names: [string; 4] = ["skip", "size", "add", "add"];
indices: [i64] = sort::stable_indices_by(borrow names[1..4], fn order::less);
print(indices);               // [1, 2, 0]
print(names[1 + indices[0]]); // add
```

借りた範囲の先頭が添字 `0` です。`names[1..4]` の二つの `"add"` は添字 `1`、`2` の順に並びます。元の配列では範囲の開始位置 `1` を足した `2`、`3` にあります。空の範囲では `[]`、要素が一つなら `[0]` が返ります。

現在の実装は、幅を 1、2、4、… と倍にしながら、各回で左から順に隣り合う二つの区間を併合します。左右に要素が残っている間は、それぞれの先頭を `invoke(less, right, left)` で比べます。`true` のときだけ右を先に取り、同じ値のときは左を先に取ります。

[名前と行番号を記録する例](../../examples/symbol_order.ceru)では、関数 `by_name` が二つのレコードの `name` を比べます。同じ `"add"` の行番号は 7、12 の順で表示されます。

#### 判定に使う基準値を保存する

[thresholds.ceru](../../examples/thresholds.ceru) では、同じ測定値を基準の異なる二つの関数で調べます。

```cerune
fn above(limit: i64) -> fn(i64) -> bool {
    return fn [limit: i64](value: i64) -> bool {
        return value > limit;
    };
}
```

```text
作るとき                   呼ぶとき                 判定
above(18) → cool           invoke(cool, 20)       20 > 18 → true
above(22) → warm           invoke(warm, 20)       20 > 22 → false
```

`[]` に書いた変数を作成時に値で取り込む無名関数をクロージャと呼びます。上の例では `limit` を保存し、`value` は呼び出すたびに受け取ります。`above` の終了後も基準値を使えます。元の変数に再代入しても保存した基準値は保たれます。

- 取り込む変数名と型を `[a: i64, b: bool]` のように列挙します。取り込める型は数値、`bool`、`string` です。関数内では読み取り専用です。変数を取り込まない場合は `fn [](n: i64) -> bool { return n > 0; }` と書けます。
- `cerune emit-ir examples/thresholds.ceru` で `$closure_0` と `$capture_0` を探します。関数本体は一つです。関数値ごとに基準値を持ち、呼出し時に本体の先頭引数へ渡します。生成した名前の番号はモジュール内の並びで決まります。
- `cerune run examples/thresholds.ceru --trace calls.jsonl` は `4` と `2` を表示します。5件を2回調べるため、無名関数の呼出しは10回です。各呼出しの位置は `invoke`、関数の定義位置は `fn` から閉じ波括弧までです。

#### どの関数が呼ばれたかを追う

`cerune emit-ir examples/count_matching.ceru` の `lower function-dispatch` には `invoke(keep, value)` のソース番号とバイト位置が付きます。関数値には同じ型の候補を識別する番号が入ります。コンパイラが呼出し箇所ごとに番号を調べる処理を生成するため、各経路は既存の条件分岐と直接呼出しを使えます。

`count` を1段目とすると、選んだ `even` または `positive` が2段目です。`--call-depth-limit 1` では `invoke` の位置で停止します。呼出し後に関数内で失敗したときは、失敗した式の位置を記録します。

同じ型の候補は、名前付き関数と無名関数を合わせて1〜16個です。同じ無名関数を異なる値で何度作っても候補は1個です。生成する分岐の量を抑えるため、各 `invoke` の候補ごとに「引数の個数 + 取り込む変数の個数 + 1」を数え、プログラム全体の合計を65,536までとします。

### 型・長さを引数にする関数

```cerune
fn first<T, const N: i64>(values: [T; N]) -> T { return values[0]; }
print(first::<string, 2>(["日本語", "予備"]));
```

`T`は型、`const N: i64`は正の配列長です。`first(["日本語", "予備"])` では要素から `T = string`、個数から `N = 2` が決まります。フィールドを渡すときも、宣言から分かる型と配列長を使います。推論に必要な情報が足りないときは `::<...>` へ宣言順に全引数を書きます。型は既存の具体型、長さは正の整数リテラル・整数定数名・外側の長さ仮引数を使い、長さは本文でi64値としても参照できます。型仮引数への数値変換は`convert<T>(value)`です。`pub fn`や`alias::first::<string, COUNT>(values)`にも対応します。

同じ `T` を取る二つの引数に `(1u8, true)` と `(2, false)` を渡すと、同じ位置の要素を照合して `T = (u8, bool)` と決まります。関数値を渡す場合も、`fn(T) -> U` に `fn(u8) -> bool` が対応すれば、`T = u8`、`U = bool` です。クロージャが取り込んだ変数は、呼出し時の引数の個数と型に含めずに照合します。

関数・`type`・`enum` の型仮引数には、`T: Integer`（整数8種）、`T: Float`（`f32` と `f64`）、`T: Number`（両方）を指定できます。[数値の型制約の例](../../examples/generic_constraints.ceru)では、コンパイル時に明示指定と推論に同じ条件を適用します。

v0.14.0 開発版では、`T: Record` で `T` を名前付き積型に限定できます。`borrow row: T` でその値を読み、`fn(borrow T) -> i64` でその値を読む関数を渡せます。[配送伝票の集計](../design/generic-functions.ja.md#レコードの借用と操作の指定)では、必要な操作をレコードの欄に宣言します。

同じ型・長さは一つの通常関数へ具体化します。本文は使われた具体型ごとに検査し、未使用テンプレートの本文全体の型検査は保証しません。短絡で実行されない呼び出しも型検査します。値引数の評価順・コピー・停止規則は通常の関数と同じです。同じ具体化への再帰は既存の関数を再利用します。`enum` にも型引数を指定できます。[型引数を持つ enum](../design/sum-types.ja.md#型引数を持つ-enum) に書き方を示します。`type Pair<T> { first: T, second: T }` の値は `Pair::<string> { first: "空", second: "海" }` と書きます。[配列の組とコピーの例](../../examples/generic_pairs.ceru) も参照してください。[推論と明示指定の比較](../../examples/generic_inference.ceru)では両方の呼出しが同じ関数を使います。詳細な制限と観測形式は[設計](../design/generic-functions.ja.md)、実行例は[generic_functions.ceru](../../examples/generic_functions.ceru)にあります。

### C 関数の宣言

```ceru
extern "C" fn hypot(x: f64, y: f64) -> f64;
print(hypot(3.0f64, 4.0f64));
```

引数は固定個数で最大64個です。各引数には8・16・32・64ビットの符号付き整数または符号なし整数、`f32`、`f64` を指定できます。戻り値には同じ型のほか `void` を指定できます。関数名は `main` 以外を選び、すべての型を宣言時に確定します。

呼出し時に、実行者が [登録した型](../design/c-ffi.ja.md)と照合します。実行中に登録名を選ぶ場合は `std:ffi` の `call`、バイト列を渡す場合は [`call_bytes`](../design/c-ffi-bytes.ja.md) を使います。

#### 登録名に共通の接頭辞を付ける

```ceru
extern "C" from "kernel32" {
    fn GetCurrentProcessId() -> u32;
}
print(GetCurrentProcessId());
```

`from "kernel32"` を付けると、実行時の登録名は `kernel32::GetCurrentProcessId` になります。呼出しは通常の関数名で書きます。[OS ごとの例](../../examples/ffi/README.md)で、実行者が登録名に対応するライブラリとシンボルを指定する手順を確認できます。

- 引用符の中は ASCII 英字か `_` で始め、以降は英数字と `_` を使います。`::` と関数名を含む登録名は最大256バイトです。
- 中括弧には関数を1件以上宣言します。外部に公開する関数には個別に `pub fn` を使います。
- 各関数は宣言を書いたモジュールに属します。同名の関数を使うには、モジュールごとに宣言し、import の別名で呼び分けます。

## 可変な束縛と再代入

変更が必要な束縛は、宣言の先頭へ`mut`を付けます。

```cerune
mut count: i64 = 40;
count = count + 2;
print(count);
```

`mut`は型ではなく、名前`count`へ再代入できることを指定します。配列の場合は、その束縛を通した要素更新も許可します。再代入では`: type_spec`を書きません。この違いにより、新しい宣言と既存の束縛への代入を区別します。

`mut`のない束縛へ再代入すると型検査エラーになります。

```cerune
count: i64 = 40;
count = 42; // エラー
```

再代入する値の型は、宣言時に解決された型と一致する必要があります。`infer`を使用した場合も、型を推論するのは宣言時だけです。

```cerune
mut value: infer = 1; // i64へ解決
value = 2;            // OK
value = 0.5;          // エラー
```

Cerune IRでは、最初の初期化と再代入を別の文として保持します。bytecodeでも初期化の`store`と再代入の`assign`を区別します。

## 条件分岐、繰り返し、ブロックスコープ

v0.14.0 開発版では、名前付き関数（`const fn` を含む）、`if` 文の各分岐、`while` と `for`、`binding-else` の `else` 節で、本体を行末の `:` と字下げで書けます。最初の文を見出しより深く、続く文を同じ数の空白でそろえます。本体の中の `return;` や `continue;` などには `;` を付けます。空行とコメントだけの行は飛ばして、次の文の位置で字下げを判定します。文法の `INDENT` は最初の文の字下げ、`DEDENT` は外側に戻る位置を表します。

空の本体には `{}` を使います。クロージャの本体、値を返す `if` 式、`match` の各腕には波括弧を使います。[バスの空席を探す例](../../examples/formatting/blocks.ceru)と[書き換え方](cli.ja.md#ソース整形)を参照してください。

**実行する文を選ぶとき**は `if` 文を使います。条件は `bool` で、最後の `else` は省略できます。`else if` を続けると、上から順に条件を評価し、最初に真になった分岐の文を実行します。`else if` は `else` の中に `if` を書いた場合と同じく、入れ子の深さに数えます。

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

**値を選ぶとき**は、`if` 式を使えます。各 `{ }` に式を一つ書き、最後に `else` を置きます。セミコロンは宣言の末尾に付けます。

```cerune
amount: = 17;
capacity: = 0;
boxes: = if capacity > 0 { amount / capacity } else { 0 };
print(boxes);
```

条件を一度評価し、選んだ側の式だけを実行します。ここでは `0` を表示します。`else if` を続ける場合も、最初に真になったところで条件の評価を終えます。`if a { 1 } else if b { 2 } else { 3 } + 10` は、選んだ値に `10` を足します。

型検査では、すべての条件に `bool` を求め、選択肢の型がすべて一致することを確認します。代入先や引数などから期待する型が分かる場合は、その型で各式を調べます。型を推論するときは、最初の選択肢の型を後続の式にも使います。例えば `if a { 1u8 } else { 2 }` の結果は `u8` です。`2i64` を書くと型の違いをその位置で報告します。

`if` 式は選んだ値をその場で使います。宣言の末尾に付ける [`?`](../design/error-handling.ja.md) は、`Result` の `Err` や `Option` の `None` を呼出し元に返します。

[商と余りを返す例](../../examples/value_selection.ceru)で `cerune emit-ir examples/value_selection.ceru` を実行すると、`lower if-value` に元の `if` 式のファイル番号とバイト範囲が表示されます。[実行記録](../design/observability.ja.md)の `Branch` は実際に調べた条件の位置と真偽を示します。選んだ式で停止すると、原因になった演算の位置と、停止までの出力を確認できます。

`while`は条件が`true`である間、本文を繰り返します。条件は本文を実行する前に毎回評価されるため、最初から`false`なら本文は一度も実行されません。

```cerune
mut count: i64 = 0;

while count < 3 {
    print(count);
    count = count + 1;
}
```

`while`の条件にも`bool`が必要です。`while`も値を作る式ではありません。

`for`は、開始文、`bool`の継続条件、更新文、本文を一つにまとめます。開始文には新しい束縛か、既存の`mut`な束縛への再代入を書けます。

```cerune
mut sum: i64 = 0;

for (mut i: i64 = 0; i < 6; i = i + 1) {
    sum = sum + i;
}
```

開始文は最初に一度だけ実行します。各回の本文を実行する前に継続条件を評価し、本文を最後まで実行した後に更新文を実行してから、もう一度継続条件を評価します。現在の構文では、開始文、継続条件、更新文をすべて省略できません。

開始文で宣言した束縛は、継続条件、更新文、本文から参照できますが、`for`の後からは参照できません。開始文が既存の束縛への再代入なら、その束縛は`for`の後にも残ります。本文は、その内側に別のブロックスコープを作ります。

`break;`は最も内側のループを終了します。`while`内の`continue;`は条件評価へ直接進みます。`for`内では更新を実行してから条件評価へ進みます。どちらもループの外では使用できません。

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

現在は外側のループを名前で指定するラベル付きの`break`や`continue`を持ちません。

波括弧で囲まれた各ブロックは新しいスコープを作ります。ブロック内の束縛は外側から見えません。内側から外側の束縛を参照でき、`mut`なら再代入もできます。

内側のブロックでは、外側と同じ名前を別の束縛として宣言できます。

```cerune
mut value: i64 = 1;

if true {
    value = 2;          // 外側のvalueを更新
    value: bool = true; // 内側だけの別のvalue
    print(value);       // boolのvalue
}

print(value);           // i64のvalue
```

Cerune IRは各束縛へ決定的なIDを付け、同じ名前でもどの宣言を参照したか区別します。構造化された`if`、`while`、`for`、`break`、`continue`はCerune IRに残ります。`for`は初期化、条件、本文、更新を別々に保持します。Bytecodeと各バックエンドIRへのlowering時に、構造化されたループは条件、本文、必要な更新、終了の経路へ変換されます。`break`と`continue`は、対象ループ内の正しい経路へのジャンプへ変換されます。

### ブロックを抜けるときに関数を呼ぶ

`defer show(n);` に到達すると、引数を左から一度ずつ評価して値を保存します。同じブロックで登録した呼出しは、ブロックを抜けるときに登録の逆順で一度ずつ実行します。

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

最初の登録で `1`、次の登録で `2` を保存します。`return` は先に `n + 1` を評価して戻り値を `3` に決めます。その後で `show(2)`、`show(1)` が実行され、最後に呼出し元が `3` を表示します。

- ブロックの末尾に達したときと、`return` や `?` で関数から戻るときは、抜けるブロックの内側から順に実行します。トップレベルの登録はプログラムの末尾で実行します。
- ループの本文では、反復ごとに呼出しを登録します。`break` と `continue` では、そのとき抜けるブロックの呼出しだけを実行します。`for` の `continue` では、更新文より先に実行します。
- 実行時停止が起きると、その位置で処理が終わります。登録した関数の途中で停止した場合も同じです。

`defer` の後には、値で引数を受け取る `void` 関数の呼出しを書きます。借用した区間を残すには `array_copy` でコピーを作ります。`defer(x);` は従来どおり `defer` という名前の関数をその場で呼びます。

資源を誰が解放するか、非同期処理をどう取り消すかは、利用する API の規則に従います。[実行順と資源の解放](../design/scope-exit.ja.md)

## 型

次の表の最初の 4 行は[組み込み型](../../src/ast.rs)です。これらの型名は言語が予約しています。同じ名前で関数や型を宣言すると、その宣言位置にエラーが出ます。

| 種類 | 書き方 | 何を表すか |
| --- | --- | --- |
| 真偽値 | `bool` | `true` または `false` |
| [整数](../../src/types.rs) | `i8`、`i16`、`i32`、`i64`、`u8`、`u16`、`u32`、`u64` | `i` は符号付き、`u` は符号なし。数値の範囲は末尾のビット数で決まる |
| 浮動小数点数 | `f32`、`f64` | 単精度、倍精度の数値 |
| [文字列](#文字列) | `string` | 不変の UTF-8 文字列 |
| [固定長配列](#固定長配列) | `[T; N]` | 型 `T` の値を正の整数 `N` 個並べる。長さも型の一部 |
| [動的配列](#動的配列) | `[T]` | 型 `T` の値を 0 個以上持つ。長さは実行時に決まる |
| [タプル](#タプルと分解束縛) | `(i64, bool)`、`(i64,)` | 要素の個数、順序、型で決まる。1 要素なら末尾にコンマを付ける |
| [名前付き積型](#名前付きproduct-type) | `type Point { x: i64, y: i64 }` | 名前を付けたフィールドをすべて持つ値 |
| [直和型](#直和型とmatch) | `enum State { Waiting, Ready }` | いずれか 1 つの選択肢。選択肢ごとにフィールドを持てる |
| [関数型](#関数を値として渡す) | `fn(i64) -> bool` | 引数と戻り値の型が一致する名前付き関数やクロージャ |

[型引数](../design/generic-functions.ja.md)は `type`、`enum`、関数に使えます。例えば `Pair<string>` では `Pair<T>` の `T` が `string` になります。関数は配列長も引数にできます。[型の選び方](../design/type-choices.ja.md)では、値の用途に合わせて型を決める例を扱います。

開発版で[型の別名](../design/type-aliases.ja.md)を `type Mass = i64;` と書くと、重さを表す `Mass` を `i64` と同じ型として使えます。[荷物を選ぶ例](../../examples/parcel_types.ceru)では `type Batch<T> = [T];` と `type Predicate<T> = fn(T) -> bool;` も使います。`Batch<Mass>` は `[i64]`、`Predicate<Mass>` は `fn(i64) -> bool` です。

`infer` は型を推論する指定、`mut` は再代入できる変数の指定です。`borrow values: [T]` は[呼び出し中に配列を借りて読む](../design/slice-parameters.ja.md)引数を表し、`-> void` は値を返さない関数を表します。

各生成先では、対応する型をその環境で扱える形式に変換します。C・LLVM・QBE・WAT・Native はいずれも文字列に対応しています。次の表は C に出力する真偽値と数値の例です。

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

整数型の範囲は次のとおりです。

| 型 | 最小値 | 最大値 |
| --- | --- | --- |
| `i8` | -128 | 127 |
| `u8` | 0 | 255 |
| `i16` | -32768 | 32767 |
| `u16` | 0 | 65535 |
| `i32` | -2147483648 | 2147483647 |
| `u32` | 0 | 4294967295 |
| `i64` | -9223372036854775808 | 9223372036854775807 |
| `u64` | 0 | 18446744073709551615 |

`u8` が表す値は 0〜255 です。格納に使うメモリ量は生成先によります。例えば、現在の生成 C や [x86-64 の Native](../../src/codegen/x86_64/layout.rs) では、配列の要素やレコードのフィールドに `u8` を選んでも、整数 1 個につき `i64` と同じ 8 バイトを使います。

バイナリファイルの読み取りと新規保存には [`std:fs::bytes`](#ファイルの読取りと新規保存) を使います。[登録した C 関数にバイト列を渡す](../design/c-ffi-bytes.ja.md)ときは `std:ffi` の `call_bytes` を使います。例えば `u8` の 4 要素を渡すと、C 側は連続した 4 バイトを呼び出し中に読み取れます。

## 真偽値と比較

`bool`には`true`と`false`の二つの値があります。`!`は値を反転します。

```cerune
enabled: bool = true;
disabled: bool = !enabled;
```

`==`と`!=`は、同じ型の数値・真偽値・文字列・配列・構造体・直和型を比較できます。左右の式を左から一度ずつ評価し、複合値は添字順・フィールド宣言順で再帰的に調べます。直和型はタグと選択中のペイロードだけを比較し、最初の不一致で比較を終えます。数値型では、さらに`<`、`<=`、`>`、`>=`を使用できます。比較結果の型は常に`bool`です。

```cerune
same: bool = enabled == true;
small: bool = 1 + 2 < 4;
different: bool = 0.1f32 != 0.2f32;
```

`bool`の大小比較と算術演算はできません。また、比較でも暗黙の数値変換は行いません。

## 条件を組み合わせる論理演算

`&&`は両方が`true`の場合に、`||`は少なくとも一方が`true`の場合に`true`を返します。左右の式はどちらも`bool`でなければならず、結果も`bool`です。数値の0と1を真偽値として扱うことはありません。

左辺を一度だけ評価し、次の規則で右辺を評価するか決めます。この仕組みを短絡評価と呼びます。

| 演算 | 右辺を評価する条件 | 省略した場合の結果 |
| --- | --- | --- |
| `left && right` | 左辺が`true` | `false` |
| `left \|\| right` | 左辺が`false` | `true` |

```cerune
count: i64 = 0;
print(count != 0 && 12 / count > 2); // false。右辺の割り算は行わない
values: [i64; 2] = [4, 9];
index: i64 = 2;
print(index == 2 || values[index] == 9); // true。範囲外の要素は読まない
```

右辺が必要な場合も一度だけ評価します。省略された右辺の関数呼び出し、`print`などの作用、実行時検査は実行しません。左辺での失敗や、必要な右辺での失敗は通常どおり停止し、エラーを隠しません。

ただし、名前解決と型検査は左右とも行います。`false && missing`や`true || 1`は、右辺を実行しなくてもコンパイルエラーです。

優先順位は強い順に、単項演算、乗除算・剰余、加減算、シフト、大小比較、等値比較、`&`、`^`、`|`、`&&`、`||`です。したがって、`a < b && c == d || ready`は`((a < b) && (c == d)) || ready`として読みます。同じ演算子が続く場合は左から結び付け、丸括弧でまとまりを変更できます。`a < b < c`を範囲比較として扱うことはありません。

論理演算は条件文だけでなく、束縛、関数の引数・戻り値、配列要素、構造体のフィールドなど、`bool`の式を置ける場所で使えます。[短絡評価のサンプル](../../examples/short_circuit.ceru)に、配列走査の例があります。

Cerune IRには`and.short_circuit.bool`・`or.short_circuit.bool`として残します。bytecodeでは条件付きジャンプ、Cでは`&&`・`||`、LLVM・QBE・Windows x86-64では分岐、WATでは`bool`を返す`if`へ変換します。右辺を先に評価してから結果を選ぶ処理にはしません。

## 数値リテラル

整数リテラルは、接尾辞があればその型を使い、なければ周囲で期待される整数型を使います。手掛かりがなければ`i64`です。

```cerune
x: i64 = 42;
```

整数リテラルは、型が決まるまで10進数字の並びとして保持されます。型が決まった時点でその範囲を検査し、収まらない値はコンパイルエラーになります。符号は単項`-`として解析しますが、`-9223372036854775808`は`i64`の最小値として使用できます。

整数の接尾辞は`i8`、`u8`、`i16`、`u16`、`i32`、`u32`、`i64`、`u64`です。接尾辞のない数字には、宣言・再代入・引数・戻り値・field・配列要素の期待型を伝えます。外側から期待型がなければ、同じ算術式の型が決まった値を手掛かりにします。

```cerune
count: i32 = 4;
first: infer = count + 1;
second: infer = (1 + 2) + count;
explicit: infer = 3000000000u32;
default: infer = 1 + 2; // 手掛かりがないのでi64
```

`first`と`second`は`i32`で、左右の順序によって型を変えません。既に型が決まった変数や接尾辞付きリテラルは読み替えず、異なる型の演算はエラーです。整数を浮動小数点として読み替えることもしません。比較の結果は`bool`ですが、比較対象の整数型は別に解決します。

配列全体が`infer`の場合は、現在の規則どおり最初の要素から要素型を決めます。`[1i32, 2]`は`[i32; 2]`ですが、`[1, 2i32]`は最初が`i64`に決まるためエラーです。明示した`[i32; 2]`には`[1, 2]`を使えます。配列の添字は引き続き`i64`なので、`u32`の位置を使う場合は`values[i64(index)]`と書きます。

接尾辞のない浮動小数点リテラルは、明示的な浮動小数点型を文脈から得られる場合、その型として扱います。

```cerune
a: f32 = 0.1 + 0.2;
b: f64 = 0.1 + 0.2;
```

この違いは、バックエンドへのloweringより前にCerune IRで解決されます。

たとえば、Cバックエンドは次のように出力できます。

```c
float cerune_a = (0.1f + 0.2f);
double cerune_b = (0.1 + 0.2);
```

期待される浮動小数点型がない場合、接尾辞のない浮動小数点リテラルは`f64`になります。

```cerune
x: infer = 0.1 + 0.2;
```

この場合、`x`は`f64`として推論されます。

リテラルの接尾辞で型を明示できます。

```cerune
a: infer = 0.1f32 + 0.2f32;
b: infer = 0.1f64 + 0.2f64;
```

浮動小数点リテラルでは科学的記数法も使用できます。

```cerune
x: f64 = 1.5e-3;
```

## 型検査

四則演算では、左右のオペランドが同じ型である必要があります。剰余・ビット演算は整数型だけで使用できます。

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

浮動小数点の各演算は、その型の精度へ最近接・偶数丸めします。乗算と加算を結果の変わるFMAへまとめません。符号付きゼロを保持し、NaNのpayloadの経路間一致は保証しません。[丸めの契約・外部compilerの条件・検証例](../design/float-rounding.ja.md)を参照してください。

整数の`+`、`-`、`*`と、符号付き整数の単項`-`は、結果がその整数型の範囲を超えた場合に実行を停止します。範囲の端から反対側の値へ暗黙に折り返しません。整数の0による除算と、符号付き整数の最小値を`-1`で割る演算も停止します。符号なし整数`u8`・`u16`・`u32`への単項`-`は禁止し、`-0u8`や`-0u32`もエラーです。整数除算は0方向へ丸めます。

v0.7.0では `import "std:runtime" as rt;` を書くと、`rt::attempt::<u8>(255u8 + 1)` で `integer-overflow` と加算の位置を `Err` として受け取れます。[失敗時の評価順](../design/runtime-diagnostics.ja.md)と[パケットのサイズを計算する例](../../examples/runtime_arithmetic.ceru)を参照してください。

`rt::attempt::<bool>(d != 0 && 8 / d > 1)` は `d` が 0 なら左辺で判定を終え、`Ok` に `false` を返します。`rt::attempt::<bool>(8 / d > 1)` では同じ入力で除算を実行し、`Err` に `division-by-zero` と除算の位置を返します。[真偽値の例](../../examples/runtime_boolean.ceru)

Cerune VMでは、失敗した演算の種類、型、bytecode命令番号、ソース位置を診断します。生成されるC、LLVM IR、QBE IR、WebAssembly Text、Windows x86-64 assemblyにも対応する検査またはtrapが残るため、どこで範囲を守っているか観測できます。

異なる数値型を組み合わせるときは、変換先の型を明示します。

たとえば、次の式は左右のオペランドが`i64`と`f64`であるため型エラーになります。

```cerune
x: infer = 1 + 0.1;
```

変数束縛に明示した型は、解決された式の型と一致するか検査されます。

```cerune
x: f32 = 0.1 + 0.2;
```

この例では、変数束縛に指定した`f32`が、接尾辞のない浮動小数点リテラルに期待される型を与えます。そのため式全体が`f32`として扱われます。

この決定はCerune IRに記録され、各バックエンドで繰り返し計算されることはありません。

比較演算でも左右のオペランドは同じ型である必要があります。比較する値の型と、結果の`bool`はCerune IRで別々に観測できます。

## 指定したビット幅で計算する

レジスタやハッシュの計算では、結果の下位 N ビットを次の計算に使うことがあります。関数の形で書く次の3つの演算を使います。両方の引数と結果は同じ整数型です。

| 式 | 結果 | 計算 |
| --- | --- | --- |
| `wrapping_add(255u8, 1u8)` | `0` | 256 の下位8ビット |
| `wrapping_sub(0u8, 1u8)` | `255` | −1 の下位8ビット |
| `wrapping_mul(100i8, 2i8)` | `-56` | 200 の下位8ビットを符号付きで読む |

```text
255u8 + 1u8                → integer-overflow
wrapping_add(255u8, 1u8)   → 1 00000000 → 00000000 → 0u8
```

N は型のビット数です。計算結果を 2 の N 乗で割った余りを 0 以上にそろえ、符号付きなら2の補数として読みます。引数を左から1回ずつ評価した後にこの規則を適用します。`wrapping_mul(255u8 + 1u8, 0u8)` は最初の引数の `+` で停止します。

`const LAST: u8 = wrapping_sub(0, 1);` でも同じ結果になります。同じモジュールに同名の関数宣言があれば、その関数を呼びます。元の演算名は `emit-ir` と `emit-bytecode` に残ります。定数畳み込みで値に置き換えた式は[変換記録](../design/ssa-constant-folding.ja.md)から追えます。

[レジスタとハッシュの例](../../examples/wrapping.ceru)では `u32` の加算結果が左の引数より小さくなると繰上がりが起きたと分かります。続いて各バイトを処理するたびに積の下位32ビットを残して、文字列 `hello` のハッシュを求めます。

## 剰余とビット演算

ビットは、数を表す0と1の並びです。`u8`なら8個のスイッチのように考えられます。剰余とビット演算は、実装済みの8種類の整数型で使用できます。`bool`や浮動小数点には使えません。

| 演算 | 意味 | 例 |
| --- | --- | --- |
| `a % b` | 割り算の余り | `7 % 3`は`1` |
| `a & b` | 両方が1のビットだけを残す | `6u8 & 3`は`2u8` |
| `a \| b` | どちらかが1なら、そのビットを1にする | `6u8 \| 3`は`7u8` |
| `a ^ b` | 片方だけが1なら、そのビットを1にする | `6u8 ^ 3`は`5u8` |
| `~a` | 元の型の幅だけ0と1を反転する | `~0u8`は`255u8` |
| `a << b` | 左へbビット動かす。範囲外なら失敗 | `3u8 << 2`は`12u8` |
| `a >> b` | 右へbビット動かす | `12u8 >> 2`は`3u8` |

二項演算は左右が同じ整数型で、結果もその型です。シフト量も左辺と同じ型に揃えます。接尾辞のないリテラルには周囲の型を伝えられるので、`value: u8 = 1 << 3;`と書けます。既に型が決まった値を暗黙に変換することはありません。

剰余は、0方向へ丸める整数除算と整合します。0でない余りの符号は左辺と同じです。`-7 % 3`は`-1`、`7 % -3`は`1`です。右辺が0なら停止します。符号付き整数の最小値を`-1`で割った余りは`0`であり、除算そのものとは異なり成功します。

シフト量は、0以上、元の型のビット数未満でなければなりません。`0u8 << 8`も失敗します。`<<`は数学上の「2のb乗を掛ける」結果が元の型に収まる場合だけ成功します。`128u8 << 1`は0へ折り返さず失敗します。ビットを意図的に捨てる左シフトは別の操作として扱う方針で、まだ実装していません。

符号付き整数のビット演算は2の補数表現に従います。`>>`は符号を保つので、`-3i8 >> 1`は`-2i8`です。符号なし整数では左側を0で埋めます。右シフトでは下位ビットが落ちるため、通常の整数除算とは負数の丸め方が異なります。

これらの二項演算は左辺、右辺の順に一度ずつ評価します。左辺で失敗したら右辺は実行しません。`&`・`|`には論理演算のような短絡評価はありません。`0u8 & (1u8 % 0)`も失敗します。ただし、外側の`&&`や`||`が右辺全体を省略する場合は、その中のビット演算も実行しません。

比較はビット演算より優先されるので、ビットの有無を判定するときは`(flags & mask) != 0`と括弧を付けます。[ビットフラグ](../../examples/bit_flags.ceru)、[リングバッファ](../../examples/ring_buffer.ceru)、[部分和](../../examples/subset_sum_bits.ceru)に使用例があります。

Cerune IRとbytecodeには`rem.u8`、`bit_and.u8`、`bit_or.u8`、`bit_xor.u8`、`bit_not.u8`、`shl.checked.u8`、`shr.u8`のように、演算と型を残します。VMの失敗には元の`NodeId`と`Span`を対応付けます。型の範囲、シフト量、剰余の0除算を、演算の種類ごとに区別して診断します。

## 明示的な数値変換

値を正確に保つ数値変換には、同じ意味の二つの書式があります。

```cerune
value: i64 = 42;
compact: infer = i64(value);
explicit: infer = convert<i64>(value);
```

現在は`i8`・`u8`・`i16`・`u16`・`i32`・`u32`・`i64`・`u64`・`f32`・`f64`の全組み合わせで明示変換できます。値を変えずに変換先で表せる場合だけ成功し、表せなければ実行を停止します。切り捨て、丸め、折り返しはしません。`bool`、配列、構造体との変換は使えません。

```cerune
count: u32 = 3000000000;
wide: i64 = i64(count);
back: u32 = convert<u32>(wide);
```

`i32`から`i64`への変換は全値で成功しますが、`u32`から`i32`への変換は同じ32ビットでも失敗し得ます。変換元と変換先の型はVMの失敗理由にも残ります。
`value: i32 = 2147483648;`はリテラルのコンパイルエラー、`i32(2147483648)`は`i64`の値を評価した後の実行時の変換失敗です。

両方の書式で、括弧内の式を一度だけ評価します。入力へ変換先の型を伝えて計算の意味を変えることはありません。入力が数値以外ならコンパイルエラーです。引数は一つ必要で、末尾のカンマは使用できます。変換は値を返す式なので、単独の文としては使いません。

### 浮動小数点を含む変換

| 変換 | 成功する条件 |
| --- | --- |
| 整数から浮動小数点 | 同じ整数を変換先で正確に表せる |
| 浮動小数点から整数 | 有限の値で、小数部分がなく、範囲内で、マイナスのゼロではない |
| `f32`から`f64` | NaN以外。無限大とゼロの符号も保つ |
| `f64`から`f32` | NaNではなく、同じ値を正確に表せる。無限大とゼロの符号も保つ |
| 同じ型 | NaNの内部情報や符号のビットも含め、元の値をそのまま保つ |

```cerune
print(f64(1 / 2));       // 0: 整数の割り算をしてから変換
print(f64(1) / f64(2));  // 0.5: 小数で割り算
print(i32(3.0));         // 3
print(f32(1.5));         // 1.5
// print(i32(3.7));      // 小数部分がなくなるので失敗
// print(f32(16777217)); // 同じ整数を表せないので失敗
// print(f32(0.1));      // 入力のf64の値をf32で正確に表せないので失敗
// print(i32(-0.0));     // ゼロの符号がなくなるので失敗
```

検査するのは、括弧内の計算が終わった時点の値です。通常の浮動小数点の計算やリテラルの読み取りには、引き続き丸めがあります。変換を使っても、数学上の値を無限の精度で扱えるようにはなりません。例えば`f32(0.1f32)`は既に丸められた入力をそのまま保ちます。`f64(0.1f32)`はその値を正確に広げるため、`f64`のリテラル`0.1`とは異なります。

変換の失敗には、変換前後の型、理由、ソース上の位置が残ります。範囲外、精度の喪失、整数にできない無限大・NaN、型を変えるNaN、整数にできないマイナスのゼロを区別します。小数部分の切り捨ては、次の`trunc`で明示します。

### 小数部分を切り捨てる変換

`trunc<T>(value)`は`f32`・`f64`から整数型`T`へ、ゼロに近づく方向で変換します。`T`は`i8`・`u8`・`i16`・`u16`・`i32`・`u32`・`i64`・`u64`です。

| 入力例 | 結果 |
| --- | --- |
| `trunc<i64>(3.7)` / `trunc<i64>(-3.7)` | `3` / `-3` |
| `trunc<u8>(255.9)` / `trunc<i8>(-128.9)` | `255` / `-128` |
| `trunc<u64>(-0.9)` / `trunc<u64>(-0.0)` | どちらも`0` |
| `trunc<u8>(256.0)` / `trunc<u8>(-1.0)` | `conversion-out-of-range`で停止 |
| NaN・正負の無限大 | `conversion-not-finite`で停止 |

入力を一度だけ評価してから、非有限値、切り捨て後の整数範囲の順に検査します。入力の型は変換先から推論し直しません。整数の入力や浮動小数点の変換先はコンパイルエラーです。`convert<T>`・`T(value)`の正確さの検査は変わりません。

`const`の評価と型引数を指定する関数でも使えます。`trunc`はキーワードではなく、通常の関数名や変数名にも使えます。組み込みの`trunc<T>(value)`とユーザー関数の`trunc::<T>(value)`は構文で区別します。

IR・bytecodeには`convert.trunc`、バックエンドIRには`Rounded { rounding: Truncate, overflow: Checked }`を保持し、型・ソース位置とともに観測できます。[設計](../design/truncating-conversions.ja.md)と[実行例](../../examples/truncating_conversions.ceru)を参照してください。

### 丸め方と飽和を選ぶ

`trunc<T>`と同じ入力・変換先の条件で、次の操作も使えます。入力を一度だけ評価し、丸めた後に整数型の範囲を調べます。

| 操作 | 規則 | `2.5` / `-2.5` |
| --- | --- | --- |
| `floor<T>(x)` | 小さい整数へ | 2 / -3 |
| `ceil<T>(x)` | 大きい整数へ | 3 / -2 |
| `round<T>(x)` | 最寄り。同距離ならゼロから遠い方 | 3 / -3 |
| `round_ties_even<T>(x)` | 最寄り。同距離なら偶数の方 | 2 / -2 |

通常はNaN・無限大で`conversion-not-finite`、丸め後の範囲外で`conversion-out-of-range`となります。負のゼロは整数の0になります。型・引数個数の誤りはコンパイルエラーです。

全5操作に`saturating_`付きの形もあります。例えば`saturating_round<u8>(300.0)`は255です。下限未満・負の無限大は最小値、上限超過・正の無限大は最大値、NaNは0へ写します。入力式自身の失敗は捕捉しません。

丸め方と範囲外の方針はAST・IR・bytecode・backend IRで保持し、テキストにも`convert.round` / `convert.saturating_round`のように区別して出力します。定数評価では元の式と結果をIRに残します。[生成手順と観測の設計](../design/rounding-conversions.ja.md)、[丸め方](../../examples/rounding_conversions.ceru)、[飽和](../../examples/saturating_conversions.ceru)の例を参照してください。名前はキーワードではなく、通常の関数呼び出し・比較・ユーザー定義の型引数付き呼び出しでも使えます。

### 変換を観測する

入力側の計算で失敗した場合は、その計算の位置を報告します。例えば`i64(1 / 0)`は変換に到達する前に除算で停止します。

Cerune IRでは変換前後の型、入力、元の書式とソース位置を保持します。二つの書式は同じ種類の処理で、書式の違いは出自情報です。整数同士は従来の`ConvertInteger`と`convert.checked i32 -> u32`、浮動小数点を含む変換は`ConvertNumeric`と`convert.exact i64 -> f64`で表します。どちらも対応するCerune IRの`NodeId`と`Span`を命令の出自として保持します。

C・LLVM・QBE・WAT・Windows x86-64では整数を64ビットで保持し、小さい整数型への変換には範囲検査を生成します。浮動小数点を含む変換はバックエンドIRにも型付きの操作として残し、表現を変えてよいか検査する処理を生成します。同じ型への変換は生成コードに命令を追加せず、Cerune IRとbytecodeには明示変換を残します。整数から`i64`への変換にも追加の実行処理は不要ですが、浮動小数点から`i64`への変換には検査が必要です。

`convert`はキーワードではありません。`convert(value)`という通常の関数呼び出しや、変数を比較する`convert < limit`は引き続き使えます。`convert<型>(式)`の形は組み込みの変換で、同名のユーザー関数の定義によって意味は変わりません。ユーザー定義の型引数付き関数は`name::<型>(式)`の書式で呼び出します。

## 標準モジュールを使う

`import "std:num::format" as fmt;` と書くと、`fmt::decimal_u64(6896u64)` で `"6896"` を作れます。[整数を文字列に変換する](#整数を文字列に変換する)では、同じ値を 10 進数と 16 進数で表す方法も紹介します。

[経過時間の例](../../examples/time/elapsed.ceru) は `std:time` の `monotonic_ns()` を処理の前後で呼びます。

`import "std:gui" as gui;` と書くと、同梱の関数を `gui::button(1, "Add one")` のように呼び出せます。[Counter](../../examples/gui/counter.ceru) では、ボタンの番号 `1` を使って入力と処理を対応付けます。

```text
gui::begin → gui::button → gui::present     画面を送る
                                  ↓
        count を更新 ← gui::next_event     操作を受け取る
```

`gui::next_event()` が返した種別が `gui::ACTIVATE` で番号が `1` なら、カウンタを増やして次の画面を送ります。[実行方法](../../examples/gui/README.md)と[イベントの記録・再生](../design/gui.ja.md)を試せます。

[標準モジュール一覧](../design/standard-modules.ja.md)には、描画、ファイル、子プロセス、SQLite、TCP などの読み込み名と、ソース位置を調べる方法があります。

## 出力

`flush();`は標準出力の保留中の出力を接続先へ渡す組込み文です。引数・戻り値はなく、`flush`は予約語です。失敗した場合は後続処理を実行せず、操作とソース位置を診断します。画面描画や永続保存は保証しません。HIR・MIR・SSA・VMと全生成経路に対応し、操作は`flush.stdout`として観測できます。[契約と対応範囲](../design/standard-io.ja.md)、[実行例](../../examples/io_protocol/explicit_flush.ceru)を参照してください。

マイナスのゼロは`-0`と表示します。符号を隠して`0`に書き換えることはしません。

`print(expression);`は全経路で真偽値・数値・`string`・固定長配列・構造体・直和型を受け付けます。複合値は`[1, 2]`・`{x: 1}`・`Found{text: "空"}`の形で表示し、入れ子の文字列を引用・エスケープします。引数を完全に評価してから表示を開始し、最後にLFを一つ付けます。[表示形式と生成手順](../design/aggregate-values.ja.md)を参照してください。

Ceruneは、観測対象となる浮動小数点数の挙動が見えるだけの精度を保って出力します。

現在の出力形式は次のとおりです。

```text
bool   `true`または`false`
i8 / u8 / i16 / u16 / i32 / u32 / i64 / u64    整数として出力
f32    有効数字9桁
f64    有効数字17桁
```

有効数字は、小数点以下だけでなく整数部分も含めた桁数です。有限の値は、表示を同じ型で読み戻したときに元の値になる精度で出力します。末尾の不要な小数のゼロは省きます。

有効数字で丸めた後の10進指数が`-4`未満、または有効数字の桁数以上なら、`e`を使う指数表記にします。それ以外は通常の小数表記です。指数には符号と最低2桁の数字を付けます。例えば`1e-20`は`9.9999999999999995e-21`と表示され、`0`にはなりません。これは約10のマイナス20乗を意味し、長い数字の部分は`f64`に保存された近似値を表しています。

表示は値を変更しません。`1.0 + 1e-20 == 1.0`が`true`になるのは計算時の丸めであり、表示が小さな値を消しているわけではありません。[小さな数値の例](../../examples/small_values.ceru)で確認できます。

VMはこの規則で整形し、生成C・LLVM・QBE・Nativeは`snprintf`の`%.9g`・`%.17g`を使います。WATは`format_f32_v1`・`format_f64_v1`から同じ規則の整形済みバイトと全長を受け取り、検査後に`write_stdout_v1`で書き込みます。

WATの整数・真偽値は生成コードで整形します。文字列・引用・区切りを含むすべての通常出力に[版付きhost契約](../design/wat-output-host.ja.md)を使い、部分失敗時の要求/受理数と出自を保持します。内部メモリは公開しません。

VMの無限大は`inf`・`-inf`、NaNは`NaN`と表示します。生成コードでの特殊値の綴りは対象の実行環境に依存します。NaNの内部情報は`print`の十進表示では区別できません。

たとえば、次の`f32`の計算では、短く丸められた小数ではなく浮動小数点数による近似値が見える場合があります。

```cerune
x: f32 = 0.1 + 0.2;
print(x);
```

各バックエンドは、自身の対象環境の規約に従って実装しながら、この観測可能な出力の振る舞いを保つ責任を持ちます。


## コンパイル入力の上限

構文・式の深さと、ファイルの個別バイト数・合計・件数を検査します。超過時は診断して停止し、既存成果物を保持します。既定値とRust APIの指定方法は[コンパイル入力の上限](../design/frontend-limits.ja.md)を参照してください。
