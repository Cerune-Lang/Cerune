# 入力の誤りを呼出し元で扱う

[English](error-handling.en.md) · [実行例](../../examples/modules/port.ceru) · [直和型](sum-types.ja.md) · [実行時停止の記録](runtime-diagnostics.ja.md) · [途中で関数を抜けるときの解放順](scope-exit.ja.md)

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

## 呼出し元に何を渡すか

検索では見つかった位置が 0 の場合もあります。[`Option<T>`](../../src/standard/option.ceru) なら `Some { value: 0 }` と `None` で、先頭で見つかった場合と見つからなかった場合を表せます。理由で次の処理を選びたいときは、上のポート番号のように [`Result<T, E>`](../../src/standard/result.ceru) の `E` に理由を持たせます。

どちらも標準モジュールが公開する通常の [enum](sum-types.ja.md) です。既存の型検査で `match` が全候補を扱うことを確かめられます。独自の型を返す既存の関数は、そのまま呼べます。例えば `parse_i64` は数値としての誤りを返し、ポート番号の範囲を判断するのは `port` です。途中まで受信したバイト列も必要な TCP では、状態とデータを一緒に返す `Outcome` が役立ちます。

### 標準モジュールに置く理由

各アプリが同じ形の列挙型を宣言すると、ライブラリごとに型名が変わり、受け渡すたびに変換が要ります。同梱の宣言を参照すれば、型引数の一致、値のコピー、配列の解放に通常の列挙型の規則を使えます。組込み型として専用の表現を設ける利点は、現在の利用例では小さいと判断しました。

[`Result` を返す関数の試験](../../tests/support/propagate.rs)では、`load();` とだけ書くと戻り値の使用を求める診断が出ます。これは値を返す関数に共通する検査です。`saved: = load();` と書けばその値を保存でき、後で `saved` を読むかは呼出し元が決めます。失敗時に続けるか、呼出し元に返すかをコードから読めるよう、今は `match`、binding-else、`?` を使います。失敗を一律に停止へ変える `unwrap` は提案段階です。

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

[改行を探す例](../../examples/line_sizes.ceru)の `(end, next): (i64, i64) = items::find_range(borrow data, borrow newline)?;` も同じ順です。見つかれば二つの位置から行の長さを計算し、見つからなければ `None` を返します。どちらの戻り方でも、その時点までに登録した `defer` が戻る直前に働きます。

型は `std:option` と `std:result` の宣言で識別します。別名で import しても同じ型です。成功したときは `match` のパターンで受け取る値を宣言した変数へコピーします。配列を変更したときの独立性、確保量の上限、ブロック末尾での解放順は、手で同じ分岐と宣言を書いた場合に従います。

たとえば、[8個の値を順に読む試験](../../tests/support/generic_cases.rs)では、入力が3バイトなら4回目の読取りで `None` を返します。残り4回の読取りは実行されません。各 `?` はその場で失敗を判定するため、8行続けても[構文の深さ](frontend-limits.ja.md)は同じです。

## binding-else で数字の行だけを合計する

公開版 v0.13.0 の [total.ceru](../../examples/modules/total.ceru) は、入力の書式が違う行や `i64` の範囲を超えた行を飛ばします。どちらも次の行へ進むので、必要な `Value` だけを指定できます。

```ceru
num::ParseI64::Value { value: n } = num::parse_i64(text) else {
    print("skipped");
    continue;
};
sum = sum + n;
```

v0.14.0 開発版では、同じループの中で `else:` の次の行から、一致しなかったときの処理を字下げして書けます。

```ceru
num::ParseI64::Value { value: n } = num::parse_i64(text) else:
    print("skipped");
    continue;
sum = sum + n;
```

`continue;` の後で字下げを戻すと、`else` の本体が終わります。数値を読み取れた行だけが `sum = sum + n;` に進みます。どちらの書き方でも `skipped` が 2 回、その後に `7` が表示されます。

```text
1行ごとに parse_i64 を1回呼ぶ
    ├─ Value         → n を取り出す → 合計に加える
    └─ それ以外      → skipped と表示 → 次の行へ
```

`cerune run examples/modules/total.ceru --trace total.jsonl` を実行します。合計は `12 + (-5) = 7` です。`num::ParseI64::Value` を指す `branch` の `taken` を順に読むと、`true, false, false, true` となります。

- `binding-else` は、パターンが一致したときに名前を束縛し、一致しなければ `else` に進む文です。先頭の `let` は省略できます。波括弧で囲む場合は `};` で閉じ、字下げで書く場合は中の文にだけ `;` を付けます。
- 関数の本体やループなどのブロックで使えます。型名とフィールドは [`match`](sum-types.ja.md) と同じ書き方です。たとえば `o::Option::<i64>::Some { value: n }` と書けます。受け取った値はそのブロックの後続の文で読めます。
- `else` の全経路で `return`、ループ内では `break` や `continue` も使って、後続の文を実行する前に抜けます。値の種類に応じて異なる処理をしたい場合は `match` を使います。
- [入れ子の上限](frontend-limits.ja.md)にはパターン直後の `=` からブロックの末尾まで2段を加えます。右辺の計算が途中で停止した場合、[停止理由と位置](../../tests/support/binding_else.rs)はその演算を指します。

## 呼出し元が判断できること

[件数を保存して平均を出す例](../../examples/files/count_report.ceru)では、入力を読み、処理件数を保存し、合計120ミリ秒を件数で割ります。どこで失敗したかによって、その後の表示とファイルの内容が変わります。

| 入力と保存先 | 判断する場所 | 実行結果 |
| --- | --- | --- |
| `x` または `i64` に収まらない整数 | `parse_i64` の結果を `binding-else` で調べる | 保存前に関数から戻り、呼出し元が `continued` と表示する |
| `0`、新規 | 保存後に `rt::attempt::<i64>(120 / count)` を評価する | `division-by-zero` を受け取って続行する。ファイルには `0` が残る |
| `4`、前の `0` が残っている | `write_new` が `already-exists` で停止する | `saving` まで表示。ファイルには `0` が残る |
| `4`、新規 | 同じ計算の `Ok` から値を取り出す | `30` と `continued` を表示する |

[実行手順](../../examples/files/README.md)では、入力と保存先を自分で変えて試せます。`?` は式が返した値を調べます。`attempt` には[対応する計算](runtime-diagnostics.ja.md)を渡します。現行版では、`write_new` と割り算を含む関数の呼出しを `attempt` に渡すと、コンパイラが保存の行を指摘します。例では保存を先に実行し、計算の結果だけを受け取ります。

### 入力と計算

| 操作 | 値を使って続けられる場合 | 停止する場合 |
| --- | --- | --- |
| [起動引数](../../tests/program_arguments/mod.rs) `env::arg` | 引数の個数以上の添字は `Missing` | 負の添字は `invalid-index` |
| [行入力](line-input.ja.md) `io::read_line` | 行と EOF を `Line` と `End` で判定 | 読取り失敗、不正な UTF-8、上限超過。読取り済みのバイトは消費済み |
| [時計](../../tests/modules/time.rs) `time::monotonic_ns` | 同じ時刻が連続しても各値を順に使える | 再生用の列を使い切り、次の値を要求すると `clock-samples-exhausted` |
| [整数演算と添字](runtime-diagnostics.ja.md) | `attempt` で対象の失敗を `Err` として受け取り、理由と位置を調べる | 通常のゼロ除算や範囲外の添字はその式で停止。呼出し深さの上限に達すると `attempt` の中でも停止 |

### 外部の状態が変わる操作

再試行する前に、最初の操作で何が完了したかを確認します。表ではモジュール名の先頭の `std:` を省いています。

| 操作 | 次の処理を選ぶための情報 |
| --- | --- |
| [ファイル](file-io.ja.md) `fs`、`fs::bytes` | 読取りや新規保存に失敗すると停止。診断の `created` で作成の有無を、`transferred` で確認済みの量を読む。`progress=unknown` なら実際の内容を調べる。 |
| [子プロセス](subprocess-execution.ja.md) `process::run` | `Outcome.report` の `started`、`exit`、`failure`、`cleanup` と、手元に残った `stdout`・`stderr` を確認する。終了コードが 0 以外でも結果を読める。 |
| [TCP](tcp-client.ja.md) `net::tcp` | `receive_exact` が途中で EOF に達しても、受け取った `bytes`、`transferred`、`eof` を調べられる。送信先が処理を終えたかどうかは相手の応答で確かめる。 |
| [HTTPS](secure-clients.ja.md) `net::https::get` | `status`、HTTP の `code`、本文の `complete` を順に調べる。404 を最後まで受信した場合も通信は `Ok`。配列の使用量上限を超える場合は接続前に停止する。 |
| [非同期処理](async-io.ja.md) `process::task`、`net::tcp::task` | 受付番号が 0 なら開始時の `state` を読む。受付後は取消を要求しても `poll` で結果を回収し、`Cancelled` の値から処理済みの量を確認する。 |
| [SQLite](sqlite.ja.md) `db::run` | `transaction`、`failure`、`rollback_failure` を調べる。行を Cerune の値に変換する際にヒープ上限を超えると更新を取り消して停止する。 |
| [C 関数](c-ffi.ja.md) `ffi` | 動的な `call` と `call_bytes` は権限不足を `PermissionDenied` で返す。後者は `called`、`processed`、`release_called`、`release_code` も返す。同じ権限不足で静的な `extern "C"` 呼出しは停止する。 |

### 新規保存が途中で止まったら

`港` の UTF-8 表現は `E6 B8 AF` の3バイトです。最初の1バイトを受け取ったと接続先が答えた後、保存に失敗したとします。現在の `write_new` はそこで停止します。実行後に [file-v1 の記録](file-io.ja.md)から次のことを調べられます。

| 記録 | ファイルをもう一度扱う前に確認すること |
| --- | --- |
| `created=yes`、`transferred=1`、`progress=known` | [部分書込みの試験](../../tests/file_io/partial_write.rs)では `E6` が残ります。再び同名で新規保存を試すと `already-exists` で停止します。 |
| `transferred=1`、`progress=unknown` | [WAT の試験](../../tests/file_io/wat.rs)では、残りの受理数が不正なとき、実際に残った長さは1バイトまたは3バイトです。再開位置を決めるには内容の確認が必要です。 |
| `cleanup=failed` | 書込みとファイルを閉じる処理が両方失敗したときは書込みの失敗が主な理由です。閉じる処理だけが失敗したときの理由は `close-failed` です。 |
| `permission-denied` | ファイル名に対する許可を確認します。許可の検査はファイルを開く前に行います。 |

部分書込み後にプログラムが処理を続ける API の案を [#677](https://github.com/Cerune-Lang/Cerune/issues/677) で検討します。判断材料は作成の有無、確認済みの量、その確かさ、閉じた結果です。どの失敗を値で受け取るかを [#342](https://github.com/Cerune-Lang/Cerune/issues/342) で、誰が資源を解放するかを [#672](https://github.com/Cerune-Lang/Cerune/issues/672) で検討します。

## 同じ NUL 検索を2つのアプリで試す

`std:bytes` の `find` は、借りた範囲の先頭を 0 として最初に一致したバイト位置を返します。範囲の先頭が NUL なら `Some { value: 0 }`、範囲内に NUL がなければ `None` です。呼出し側が、その結果をどう扱うか決めます。

| 入力 | 期待する結果 |
| --- | --- |
| [Repolarium の Git 出力](https://github.com/Cerune-Lang/Repolarium/blob/df7f7d16c54fe6ddf1bde91251acf688393c0446/tests/status_records.ceru) | 正常な変更の後にパスが空の `? ` と NUL が続くと、件数表示と一覧はどちらも `incomplete path` を返します。途中の集計は破棄し、次のリポジトリを調べられます。 |
| [Symnexa の ELF 文字列表](https://github.com/Cerune-Lang/Symnexa/blob/53936490f18b32b0954ea613238f8b55f9c866a9/examples/pc32/name_test.ceru) | 文字列表から終端の NUL を除くと、ファイルの次のバイトが NUL でも `main` の検索は `None` です。その後も表の先頭の空の名前を読めます。 |

各リポジトリで `cerune project test --manifest Cerune.toml --tests Cerune.test.toml --allow-read .` を実行します。HIR・MIR・SSA・VM で同じ入力を使います。Repolarium の `short-branch` は配列の割当て上限を 848 バイトから 847 バイトに下げた例で、停止前の2行と `std:string` の停止位置まで照合します。

## 生成過程を追う

`cerune emit-ir examples/modules/port.ceru` で分岐と早期の `return` を探します。生成した分岐と失敗時の `return` は `?` の位置を指し、右辺の計算で起きた停止は元の演算を指します。[試験](../../tests/support/propagate.rs)では手で展開した関数と比較し、計算中のゼロ除算では理由・位置・停止前の出力まで照合します。

v0.13.0 では `rt::attempt::<i64>(if ready { 9 / n } else { 4 })` の[実行記録](observability.ja.md)に `ready` の位置と真偽が残ります。`ready` が真で `n` がゼロなら、`Err` は `9 / n` の位置を示します。記録から除数の内部検査を省くため、この例の `Branch` は1件です。[分岐と停止位置の試験](../../tests/support/value_selection.rs)

[プロジェクトの試験](../../tests/modules/project_test_run.rs)では、`?` で返した値を表示して終わる例と、同じ表示の後で `7 / 0` を計算する例を比べます。どちらも表示は `Err{error: 0}` の1行です。前者の期待は `normal`、後者は `runtime-stop` と除算の理由・位置です。期待を入れ替えると、出力が一致しても両方とも `FAIL` になります。
