# コンパイル時定数

[English](constants.en.md)

## 名前を付けた値を使う

ファイルの先頭など、関数の外で `const` に名前、型、初期値を書きます。コンパイラが初期値を計算するので、関数や式、フィールドの既定値から、同じファイルの後で宣言した定数も参照できます。

```cerune
const STEP: u64 = 64;
const LIMIT: u64 = STEP * 2;
fn capacity() -> u64 { return LIMIT; }
print(capacity()); // 128
```

上の例は文字列を受け取る Rust API `compile(&str)` でも試せます。他のファイルに公開するときは `pub const LIMIT: u64 = 128;` と書き、利用側から `settings::LIMIT` と参照します。`pub` を使う例は入口のファイルを指定して `modules::load` で読み込みます。

| 対象 | 書き方と動作 |
| --- | --- |
| 値 | 全整数型、`f32`、`f64`、`bool`、`string`、固定長配列、タプル、`type` や `enum` で定義した値とその組み合わせ |
| 初期化式 | リテラル、定数参照、算術・比較・ビット演算、明示変換、短絡評価、`match` 式、`byte_len`・`array_len`・`concat`、配列の作成と添字、フィールドの指定・更新・参照。v0.13.0 では `if` 式と `const fn` の呼び出しも使える |
| 実行時に行う処理 | 実行時の変数の読み取り、通常の関数呼び出し、出力などは関数や実行文に書く |
| 名前 | 値は宣言時に決まる。同じファイルの型・関数・別名・変数・引数と重なる名前はコンパイラが指摘する |
| 公開範囲 | 既定はファイル内。`pub const` の型には公開された型を使う。公開値の計算には非公開定数を使える |

通常の変数宣言では、値を一度だけ代入する場合も実行時に初期値を計算します。`const` の使用箇所にはコンパイル時に計算した値が入ります。配列やレコードをコピーした後の変更は、書き込んだコピーにだけ反映されます。文字列は NUL や CR/LF を含む UTF-8 のバイト列をそのまま保持します。

## 計算した値を配列の長さに使う

同じ計算を定数の初期化と実行時の両方に使うには、関数を `const fn` で宣言します。次の例では 1 行に 2 個の値を置き、予備が必要なときはもう 1 個分を足します。`slots(1, true)` の結果は 3 です。計算結果に `COUNT` と名前を付けると、配列の型に `[i64; COUNT]` と書けます。

```cerune
const fn slots(rows: i64, spare: bool) -> i64 {
    let pairs: i64 = rows * 2;
    return if spare { pairs + 1 } else { pairs };
}

const COUNT: i64 = slots(1, true);
values: [i64; COUNT] = [10, 20, 30];
print(array_len(values)); // 3
```

v0.13.0 の [`const fn`（#678）](https://github.com/Cerune-Lang/Cerune/issues/678) では、文字列、固定長配列、`type` で宣言したレコード、`enum` で宣言した列挙値を[引数や戻り値（#747）](https://github.com/Cerune-Lang/Cerune/issues/747)に使えます。

| 目的 | 書き方 |
| --- | --- |
| 引数や戻り値の型を指定する | 整数、`f32`、`f64`、`bool`、`string` と、これらを組み合わせた固定長配列、レコード、列挙値を使う。`[[i64; 3]; 2]` のように配列を入れ子にできる。結果は `return` で返す |
| 途中の結果を保存する | `let pairs: i64 = rows * 2;` のように宣言する。`let` は省略できる。`mut` を付けた変数には再代入できる |
| 文字列を組み立てて調べる | `concat(a, b)` で文字列をつなぎ、`byte_len(text)` で UTF-8 のバイト数を求める。`==` と `!=` は NUL の後も含めてバイト列を比べる |
| 配列を調べる | `array_len(a)` で要素数を求め、`a[i]` で要素を読む。同じ型の配列を `==` や `!=` で比べると、添字の順に要素を比較する |
| レコードを読み、新しい値を作る | `previous.number` でフィールドを読み、`Packet { number: previous.number + 1, label: previous.label, readings: readings }` で新しいパケットを作る |
| 列挙値を作り、中身を読む | `PacketStatus::Need { bytes: 3 }` で残りのバイト数を記録する。`match` 式の `PacketStatus::Need { bytes: n } => n` でその数を取り出す |
| 配列を更新する | `mut` で宣言した配列に `a[i] = x;` や `a[i][j] = x;` と書く。引数を `mut` の変数にコピーして更新すると、呼び出し元には元の値が残る |
| 条件を調べ、計算を繰り返す | `if` 文・式、`while`、初期値・条件・更新式を書く `for`、固定長配列の `for … in`、`break`、`continue` を使う |
| 配列を順に読む | `for (value: infer in values)` で各要素を値として受け取る。添字も使うときは `for (i: i64, value: infer in values)` と書く。反復の開始時に配列を一度だけ評価し、途中で元の配列を更新しても、開始時の値を順に読む |
| 計算を共有する | 引数と同じ種類の値を持つ定数を参照し、他の `const fn` を名前で直接呼べる。他のファイルに関数を公開するには `pub const fn` と書く |

レコードの各フィールドと、列挙型のすべての選択肢が持つフィールドにも、定数関数の引数に使える型を指定します。タプルや動的配列を直接扱う関数は、通常の `fn` で宣言します。

配列の長さには正の整数を使います。使える値の範囲と、型を決めるときの検査は[配列の長さと定数の依存関係](constant-array-lengths.ja.md)で説明します。

列挙型の値から長さを選ぶ例が [match_values.ceru](../../examples/match_values.ceru) の `COUNT` です。`match` 式は上から順にパターンを調べ、一致した行にガードがあれば、その条件を評価します。`Some` の中身が正ならその数、それ以外なら 1 を配列の長さに使います。例の値は 2 です。

## 同じ関数で定数表を作り、実行時に照合する

[packet_sizes.ceru](../../examples/packet_sizes.ceru) は送信するデータに 2 バイトのヘッダを足し、全体が 4 バイトの倍数になるように末尾を埋めます。`packet_size` は合計を 4 で割り、商と「余りがあるか」を `block_count` に渡します。余りがあれば、もう 1 ブロック使います。

| データの長さ（バイト） | ヘッダを含む長さ（バイト） | ブロック数 | 送信長（バイト） |
| ---: | ---: | ---: | ---: |
| 0 | 2 | 1 | 4 |
| 1 | 3 | 1 | 4 |
| 2 | 4 | 1 | 4 |
| 3 | 5 | 2 | 8 |

`cerune run examples/packet_sizes.ceru` を実行すると、最初にコンパイル時に作った `TABLE` の値 `[4, 4, 4, 8]` が表示されます。実行時のループは同じ `packet_size` を 4 回呼び、全件が表と一致すると次の行に `true` を表示します。

## 4 個のパケットの開始位置を計算する

[packet_offsets.ceru](../../examples/packet_offsets.ceru) は、先ほどの送信長を配列で受け取ります。先頭を 0 とし、開始位置に送信長を足すと次のパケットの開始位置になります。最後のパケットまで足すと合計バイト数が分かるので、戻り値の配列には 5 個の値が入ります。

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

`cerune run examples/packet_offsets.ceru` では、上の計算に続いて実行時にも同じ関数を 2 回呼びます。

| 表示 | 読み方 |
| --- | --- |
| `[0, 4, 8, 12, 20]` | コンパイル時に求めた `OFFSETS`。最初の 4 個が各パケットの開始位置、最後の 20 が合計バイト数 |
| `true` | `SIZES` を変数 `sizes` にコピーし、実行時に `packet_offsets(sizes) == OFFSETS` を確かめた結果 |
| `[0, 4, 12, 16, 24]` | `sizes[1] = 8;` で 2 個目を 4 バイト伸ばして再計算した表。3 個目の開始位置が 8 から 12 に移る |
| `[4, 4, 4, 8]` | コピーを更新した後も、元の `SIZES` には最初の送信長が残る |

## 観測所名と観測項目からパケット名を作る

[packet_labels.ceru](../../experiments/images/packet_labels.ceru) では、東京の観測所で使う気温用と風用のパケット名を作ります。`packet_label` は `concat("東京\0", kind)` で観測所名と観測項目の間に NUL を 1 バイト入れます。`packet_labels` は `KINDS` のコピーを 1 要素ずつパケット名に書き換え、`[string; 2]` を返します。

`cerune run experiments/images/packet_labels.ceru` を実行すると、次の 5 行が表示されます。配列の中では NUL が `\0` と表示されるので、区切りの位置を確認できます。

| 表示 | 読み方 |
| --- | --- |
| `["東京\0気温", "東京\0風"]` | コンパイル時に `packet_labels(KINDS)` で作った `LABELS`。どちらも「東京」の 6 バイトと NUL の 1 バイトで始まる |
| `23` | `label_bytes` が `byte_len` で求めた長さを足した結果。「気温」は 6 バイト、「風」は 3 バイトなので、合計は `(7 + 6) + (7 + 3) = 23` バイト |
| `true` | 実行時にも `packet_labels` を呼び、`packet_labels(KINDS) == LABELS` で両方の名前が一致することを確認した結果 |
| `["東京\0気温", "東京\0雨"]` | `LABELS` をコピーした `changed` の 2 個目を `packet_label("雨")` に変更した後の値 |
| `["東京\0気温", "東京\0風"]` | 元の `LABELS` の 2 個目には「風」が残る |

## 直近 2 回の気温をパケットに入れる

[packet_record.ceru](../../experiments/images/packet_record.ceru) では、番号 `number`、観測項目を示す名前 `label`、気温 2 回分の配列 `readings` を `Packet` というレコードにまとめます。7 番のパケットに 18 度と 20 度が入っているとき、次に 21 度を観測したら、8 番には 20 度と 21 度を入れます。

`next_packet` は `previous.readings` をコピーし、右の 20 を左に移して、右に 21 を入れます。番号に 1 を足し、名前は引き継いで、新しい `Packet` を返します。

`cerune run experiments/images/packet_record.ceru` を実行すると、次の 3 行が表示されます。

| 表示 | 読み方 |
| --- | --- |
| `{number: 8, label: "東京\0気温", readings: [20, 21]}` | `const SECOND: Packet = next_packet(FIRST, 21);` でコンパイル時に作ったパケット |
| `true` | 実行時に `FIRST` を `current` にコピーし、`current = next_packet(current, 21);` で更新した結果が `SECOND` と全フィールドで一致した |
| `{number: 7, label: "東京\0気温", readings: [18, 20]}` | 元の `FIRST` には 7 番の気温が 2 回分とも残っている |

## パケットの受信状況から残りのバイト数を求める

[packet_status.ceru](../../experiments/images/packet_status.ceru) では、8 バイトのパケットを受け取る場面を想定します。`packet_status` は受信済みのバイト数から列挙値を作ります。5 バイト届いていれば `PacketStatus::Need { bytes: 3 }`、8 バイト届いていれば `PacketStatus::Complete {}` を返します。

次の関数は `match` 式で受信状況を調べます。`Need` のときは `bytes` の値を `n` という名前で受け取り、その値を返します。`Complete` のときは 0 を返します。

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

`cerune run experiments/images/packet_status.ceru` を実行すると、次の 5 行が表示されます。

| 表示 | 読み方 |
| --- | --- |
| `Need{bytes: 3}` | `PARTIAL` は 5 バイト受信した時点の値。残りは `8 - 5 = 3` バイト |
| `Complete{}` | `COMPLETE` は 8 バイトを受信し終えた時点の値 |
| `[3, 0]` | コンパイル時に `missing_bytes` で両方の値を調べて作った配列 `REMAINING` |
| `true` | 実行時に 5 バイト受信したときの残りが `REMAINING[0]` と一致した |
| `true` | 残りの 3 バイトを足した後の受信状況が `COMPLETE` と一致した |

## どの式を検査し、どの式を実行するか

`const SIZE: i64 = if true { 4 } else { 1 / 0 };` の値は 4 です。`if` と `match` は選んだ結果式だけを評価し、`false && (1 / 0 == 0)` も右辺を飛ばします。コンパイラは選ばれない側も含めて名前、型、使える操作、定数や関数の循環を調べます。たとえば `1 / 0` を `SIZE` に置き換えると、初期値が自分自身を参照するため、循環を報告します。`const fn` が互いを呼び合う場合も同様です。

元の宣言で `true` だけを `false` に変えると、`SIZE` が未使用でも `1 / 0` の位置に `division-by-zero` が表示されます。コンパイラは各定数を個別に評価し、プログラムの出力や生成先ファイルへの書き込みより前に、整数の桁あふれ、不正な変換、配列の範囲外の添字も検査します。実行時の失敗では、診断が失敗した演算を指し、それまでの出力が残ります。

数値演算、変換、添字検査には VM と同じ処理を使います。浮動小数点の演算結果は型の精度で丸めます。負のゼロ、無限大、NaN も値として扱います。NaN のペイロードやメモリ上の配置は処理系に依存します。文字列を含む定数には、値を計算した後もターゲットの明示とバイト出力の規則が適用されます。

### 評価にかかる処理量と停止位置

| コンパイラが数えるもの | v0.13.0 の上限 |
| --- | --- |
| 定数と `const fn` の宣言を順にたどったときの最大の深さ。計算済みの宣言も含める | 128 段 |
| 既定値を含めて展開した式のノード数 | 1 宣言あたり 100,000 個。レコードは実際に使うフィールドの既定値を展開する |
| `const fn` を呼ぶ初期化式の評価で実行するバイトコード命令数 | 1 初期化式あたり 100,000 命令。呼び出した関数の命令とループで繰り返した命令を合計する |
| `const fn` とコンパイラが生成した補助関数で、レコードや列挙値を作るときやコピーするときに扱うフィールド数 | 1 初期化式あたり合計 100,000 個。繰り返し実行した命令は、その都度加算する |
| 配列の要素に代入するたびに、添字を付けた配列の長さを合計した値 | 1 初期化式あたり 100,000。配列を実際にコピーするかどうかにかかわらず、各段の長さを足す |
| `const fn` で扱う値 1 個のフィールド数と固定長配列の要素数の合計 | 型から求めた合計が 100,000 個まで。入れ子のレコード、列挙値、配列についても各段で数える |
| `const fn` で扱う型の入れ子の深さ | 最も深いところまで 128 段。`Packet` から `readings` をたどると `Packet` → `[i64; 2]` → `i64` の 3 段 |
| `const fn` の本体と、そこから呼ぶ関数の中で `concat` が作る文字列の合計バイト数 | 1 初期化式あたり 64 MiB。コンパイラが生成した補助関数も含め、ループの途中で作る文字列もその都度数える |
| `const fn` を呼ぶ初期化式が最終的に返す値に含まれる文字列の合計バイト数 | 1 初期化式あたり 64 MiB。同じ文字列が複数の要素に入っていれば、要素ごとに数える |

`TABLE` では 4 個の要素を作る計算と、その中で呼ぶ `packet_size` と `block_count` の命令をすべて足します。100,000 命令目で評価を終えれば成功です。次の命令が必要になると、その位置で評価を止めます。実行時には同じ関数を通常の関数として呼び出せます。

`OFFSETS` では長さ 5 の配列に 4 回代入するので、長さの合計は `5 × 4 = 20` です。`a` が `[[i64; 3]; 2]` なら、`a[i][j] = x;` を 1 回実行するたびに外側の長さ 2 と内側の長さ 3 の和、つまり 5 を加えます。合計が 100,000 を超える代入で評価が止まります。`cerune emit-ir examples/packet_offsets.ceru` の `evaluation steps=` には、実行した命令数だけが表示されます。この例を開発版で試した結果は `evaluation steps=111` でした。

同じ `[[i64; 3]; 2]` でも、型から配列全体の要素数を求めるときは、外側の 2 行と各行の 3 要素を数えます。合計は `2 + 2 × 3 = 8` 個です。`Packet` なら `number`、`label`、`readings` の 3 フィールドと、`readings` の 2 要素で合計 5 個です。

v0.13.0 では、`cerune emit-ir experiments/images/packet_status.ceru` で `PARTIAL` と `COMPLETE` の計算結果を比較できます。`$tag` は選択肢の番号、`$Need$bytes` は `Need` の `bytes` を格納するフィールドです。`PARTIAL` では順に 0 と 3、`COMPLETE` では 1 と 0 です。`Complete` のときも、使わない `bytes` の格納場所を 0 で初期化します。どちらの選択肢も、型から求めたフィールド数は 2 個です。`PacketStatus` を作る命令やコピーする命令を 1 回実行するたびに、累計にも 2 個を加えます。

VM がレコードをコピーするときは、`readings` を配列への参照 1 個として数えます。そのため `Packet` を 1 回読み出すと、`number`、`label`、`readings` の 3 個を加えます。`cerune emit-bytecode experiments/images/packet_record.ceru` で `next_packet` の先頭を見てみましょう。`load 0` が引数 `previous` を読み出す命令です。

さらに、`type Pair { earlier: Packet, later: Packet }` で 2 個のパケットをまとめた場合を考えます。表の各行は、VM が命令を 1 回実行したときに加える数を示します。

| VM の命令 | `emit-bytecode` の表示 | 加えるフィールド数 |
| --- | --- | --- |
| `Construct` | `construct`、`construct.from_base` | `Pair` を作ると直下の `earlier` と `later` で 2 個。`..base` で引き継ぐフィールドも数える。各 `Packet` を作る命令ではそれぞれ 3 個を加える |
| `Load` | `load` | 変数から `Pair` を読み出すと、直下の 2 個と内側の `Packet` 2 個分で `2 + 2 × 3 = 8` 個 |
| `Index` | `array.get` | 配列から `Pair` を 1 個取り出すと、`Load` と同じく 8 個 |
| `ArrayAssign` | `array.assign` | `[Pair; 4]` の 1 要素を更新するときは、行全体をコピーするとして数える。配列の長さに `Pair` 1 個分のフィールド数を掛けて `4 × 8 = 32` 個 |

[レコードを繰り返し読み出すテスト](../../tests/constants/functions.rs)の `copies` は、ループで `snapshot: Table = data;` を実行します。`Table` は 10 行あり、各行は 3 フィールドの `Cell` を 6 個持ちます。行とセルを格納するフィールドも数えると、`Table` を 1 回読み出すたびに `10 × (1 + 6 × (1 + 3)) = 250` 個を加えます。

この例を開発版で試すと、1 回の反復で `copies` 本体が 1 回、生成された補助関数が 3 回、`Table` を読み出しました。1 回の反復で `250 × 4 = 1,000` 個です。`const N: i64 = copies(TABLE, 100);` は上限の 100,000 個で計算を終えます。回数を 101 にすると `snapshot: Table = data;` の `data` で評価が止まります。実行時の `print(copies(TABLE, 101));` は `101` を表示します。

`LABELS` の計算では、`concat` が作る文字列は 13 バイトと 10 バイトで、合計は 23 バイトです。ここで、13 バイトのパケット名を 1 回だけ作って `name` に入れ、`[name, name]` を返すとします。連結で作るのは 13 バイト、戻り値に含まれるのは 26 バイトです。

呼び出しの順を確かめるには、`packet_sizes.ceru` のコピーで `block_count` の `return` 文を `return full / 0;` に置き換えます。`TABLE` の最初の要素を計算するときに `division-by-zero` が発生し、診断が `full / 0` を指します。定数名、停止理由、関数名、命令数の後には呼び出し位置が並びます。各 `call` の `source` はファイル番号、`bytes` はその中のバイト範囲です。先頭から `packet_size(0)`、`block_count(…)` の順にたどれます。

## コンパイラが残した計算結果を読む

`cerune emit-ir examples/packet_sizes.ceru` で、コンパイラが記録した式と計算結果を表示できます。

| 表示 | 読み方 |
| --- | --- |
| `const %TABLE@` | 初期化式に続いて、計算済みの配列と `[compile-time]` が表示される |
| `evaluation steps=` | `const fn` の呼び出しを含む初期化式で実行した命令数。今回の開発版で `TABLE` を計算した例では `evaluation steps=120` と表示された |
| `const fn %packet_size@` | 定数式で呼べる関数の定義。名前の後の番号は呼び出し先の番号と対応する |
| `const %名前@ID => 値` | 定数の使用箇所から、元の宣言とそこで求めた値を確認できる |

コンパイラは型と名前を登録し、宣言を型検査してから、初期値を決めるのに必要な式と関数を VM で評価します。Cerune IR は宣言の型・初期化式・値・ソース範囲を記録します。定数を使う各式には、定数の ID に加えてその式自身の `NodeId` と `Span` が付きます。バイトコードと生成物は計算済みの値を使います。デバッグ情報に残る名前は生成先の形式によって異なります。

次の表に、v0.13.0 が各例を保存するときの IR と VM の形式番号を示します。読み込み時には、定数の初期化式を再計算して保存した値と照合します。固定長配列は[各次元に 1〜128 要素](owned-routes.ja.md#現在保存できる計算)を保存できます。

| 保存する例 | IR | VM |
| --- | ---: | ---: |
| [パケットの送信長と開始位置を整数の配列で求める](owned-routes.ja.md#関数で計算した表を読み戻す) | 65 | 58 |
| [同じ初期化式で `match` が選んだ整数を `const fn` に渡す](owned-routes.ja.md#選んだ整数を定数関数に渡す) | 66 | 59 |
| [`const fn` でパケット名を作り、文字列の配列を返す](../../experiments/images/packet_labels.ceru) | 67 | 60 |
| [気温の配列を含む `Packet` を受け取り、次の `Packet` を返す](owned-routes.ja.md#気温を記録したパケットを読み戻す) | 68 | 61 |
| [`PacketStatus` を返し、別の `const fn` の `match` 式で残りのバイト数を求める](../../experiments/images/packet_status.ceru) | 69 | 62 |

## 実行例と検証

- [constants.ceru](../../examples/constants.ceru) で型別の定数、前方参照、関数、レコードの更新、コピー、短絡評価を試せます。
- [modules/constant_settings.ceru](../../examples/modules/constant_settings.ceru) は設定値を公開し、補正に使う値をファイル内に保ちます。
- [modules/constants.ceru](../../examples/modules/constants.ceru) は別のモジュールの定数から新しい値を作ります。

VM・C・LLVM・QBE・WAT・Windows/Linux ASM・自前オブジェクトで既知の期待出力を比較します。C/LLVM の最適化あり・なし、特殊浮動小数値、使用箇所での実行時失敗も検証します。コンパイル時失敗、公開範囲、依存の合流、未使用定数、IR が記録した式の位置は個別のテストで確認します。
