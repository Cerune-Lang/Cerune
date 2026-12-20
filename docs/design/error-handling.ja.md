# 入力の誤りを呼出し元で扱う

[English](error-handling.en.md) · [実行例](../../examples/modules/port.ceru) · [直和型](sum-types.ja.md) · [実行時停止の記録](runtime-diagnostics.ja.md)

設定ファイルにポート番号が5行あります。2行目に文字が混ざり、3・4行目は範囲外です。入力を順に調べ、正しい行を使いたいとします。

```sh
cerune run examples/modules/port.ceru
```

```text
入力                      decimal の結果        port の結果     表示
8080                      Ok(8080)             Ok(8080)       8080
8x                        Err(Format)    ──→   Err(Format)    invalid decimal
65536                     Ok(65536)      ──→   Err(Range)     outside 1..65535
9223372036854775808       Err(Range)     ──→   Err(Range)     outside 1..65535
443                       Ok(443)              Ok(443)        443
```

この例は5行分の文字列をソースに記述しています。`std:num` の `parse_i64` が返す `ParseI64` を、`decimal` で `Result<i64, PortError>` に変換します。`port` は 1〜65535 の場合に限り、番号を `u16` に変換します。

## `?` が実行する分岐

```ceru
fn port(text: string) -> result::Result<u16, PortError> {
    n: i64 = decimal(text)?;
    if n < 1 || n > 65535 {
        return result::Result::<u16, PortError>::Err { error: PortError::Range {} };
    }
    return result::Result::<u16, PortError>::Ok { value: u16(n) };
}
```

`decimal(text)` を一度だけ呼び、返された値を調べます。`Err` なら `port` から直ちに戻り、`Ok` なら同じブロックの次の文へ進みます。

```text
decimal(text) ─┬─ Err  → 同じ PortError を持つ Err を port から返す
               └─ Ok   → 値を n に束縛 → 範囲を調べる → 結果を返す
```

| 関数の戻り値 | 右辺の型 | 宣言する型 | その場で返す値 |
| --- | --- | --- | --- |
| `Result<U, E>` | `Result<T, E>` | `T` | 同じ型 E のエラーを持つ `Err` |
| `Option<U>` | `Option<T>` | `T` | `None` |

関数内の宣言で `n: i64 = 式?;` のように成功時の型を明記します。`let` を書く形と `mut` も使えます。代入、引数、`for` の初期化欄には通常の式を使います。エラーを別の型に変換したいときや、同じ関数で回復したいときは `match` で各分岐を書きます。

型は `std:option` と `std:result` の宣言で識別します。別名で import しても同じ型です。成功したときは `match` のパターンで受け取る値を宣言した変数へコピーします。配列を変更したときの独立性、確保量の上限、ブロック末尾での解放順は、手で同じ分岐と宣言を書いた場合に従います。

たとえば、[8個の値を順に読む試験](../../tests/support/generic_cases.rs)では、入力が3バイトなら4回目の読取りで `None` を返します。残り4回の読取りは実行されません。各 `?` はその場で失敗を判定するため、8行続けても[構文の深さ](frontend-limits.ja.md)は同じです。

## binding-else で数字の行だけを合計する

[total.ceru](../../examples/modules/total.ceru) は、入力の書式が違う行や `i64` の範囲を超えた行を飛ばします。どちらも次の行へ進むので、必要な `Value` だけを指定できます。

```ceru
num::ParseI64::Value { value: n } = num::parse_i64(text) else {
    print("skipped");
    continue;
};
sum = sum + n;
```

```text
1行ごとに parse_i64 を1回呼ぶ
    ├─ Value         → n を取り出す → 合計に加える
    └─ それ以外      → skipped と表示 → 次の行へ
```

`cerune run examples/modules/total.ceru --trace total.jsonl` を実行します。合計は `12 + (-5) = 7` です。`num::ParseI64::Value` を指す `branch` の `taken` を順に読むと、`true, false, false, true` となります。

- `binding-else` は、パターンが一致したときに名前を束縛し、一致しなければ `else` に進む文です。`let` は通常の束縛と同じく省略できます。末尾には `;` を書きます。
- 関数の本体やループなどのブロックで使えます。型名とフィールドは [`match`](sum-types.ja.md) と同じ書き方です。たとえば `o::Option::<i64>::Some { value: n }` と書けます。受け取った値はそのブロックの後続の文で読めます。
- `else` の全経路で `return`、ループ内では `break` や `continue` も使って、後続の文を実行する前に抜けます。値の種類に応じて異なる処理をしたい場合は `match` を使います。
- [入れ子の上限](frontend-limits.ja.md)にはパターン直後の `=` からブロックの末尾まで2段を加えます。右辺の計算が途中で停止した場合、[停止理由と位置](../../tests/support/binding_else.rs)はその演算を指します。

## 呼出し元が判断できること

| 操作 | 次に起きること |
| --- | --- |
| `std:io` の行入力 | 行と EOF を値で判定。読取り異常や上限超過は入力命令で停止 |
| `std:fs` と `std:fs::bytes` の新規保存 | 失敗すると停止。[診断](file-io.ja.md)の `created` と `transferred` から、ファイルを作ったか、何バイト受理したかを確認する。同じ名前で再実行すると既存の内容が残る。 |
| `std:process::run` | `Outcome` から終了状態、失敗した段階、受け取った出力、回収状況を読む |
| 整数のゼロ除算、不正な添字、資源不足 | 該当する操作で停止。直前までの出力と発生位置を記録 |
| `std:runtime` の `attempt` | 対応する計算に明示して使うと、停止理由と位置を持つ値が返る |

`?` は既に返された値を調べます。先に表示した文字やファイルへ書いたデータは残ります。再試行は実行者が処理内容を確かめ、プログラムに明記します。

## 同じ NUL 検索を2つのアプリで試す

`std:bytes` の `find` は、借りた範囲の先頭を 0 として最初に一致したバイト位置を返します。範囲の先頭が NUL なら `Some { value: 0 }`、範囲内に NUL がなければ `None` です。呼出し側が、その結果をどう扱うか決めます。

| 入力 | 期待する結果 |
| --- | --- |
| [Repolarium の Git 出力](https://github.com/Cerune-Lang/Repolarium/blob/df7f7d16c54fe6ddf1bde91251acf688393c0446/tests/status_records.ceru) | 正常な変更の後にパスが空の `? ` と NUL が続くと、件数表示と一覧はどちらも `incomplete path` を返します。途中の集計は破棄し、次のリポジトリを調べられます。 |
| [Symnexa の ELF 文字列表](https://github.com/Cerune-Lang/Symnexa/blob/53936490f18b32b0954ea613238f8b55f9c866a9/examples/pc32/name_test.ceru) | 文字列表から終端の NUL を除くと、ファイルの次のバイトが NUL でも `main` の検索は `None` です。その後も表の先頭の空の名前を読めます。 |

各リポジトリで `cerune project test --manifest Cerune.toml --tests Cerune.test.toml --allow-read .` を実行します。HIR・MIR・SSA・VM で同じ入力を使います。Repolarium の `short-branch` は配列の割当て上限を 848 バイトから 847 バイトに下げた例で、停止前の2行と `std:string` の停止位置まで照合します。

## 生成過程を追う

`cerune emit-ir examples/modules/port.ceru` で分岐と早期の `return` を探します。生成した分岐と失敗時の `return` は `?` の位置を指し、右辺の計算で起きた停止は元の演算を指します。[試験](../../tests/support/propagate.rs)では手で展開した関数と比較し、計算中のゼロ除算では理由・位置・停止前の出力まで照合します。
