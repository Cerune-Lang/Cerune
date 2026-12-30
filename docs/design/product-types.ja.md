# 名前付きproduct typeの設計

[English](product-types.en.md)

**状態: 実装済み**

この文書は、Ceruneへ最初に導入したユーザー定義型として、名前付きproduct typeの意味、構文、可観測性、実装境界を整理します。

言語として利用するための規則は[言語リファレンス](../reference/language.ja.md)で定義します。この文書では、その規則を選んだ理由と生成物への変換も説明します。

全体のコンパイラ構成は[コンパイラ設計](architecture.ja.md)で説明します。将来機能の未決定な案は公開設計へ混ぜず、合意した時点で対応する設計文書へ追加します。

## 目的

product typeは、複数の値を名前付きのfieldへまとめ、一つの意味を持つ値として扱うための型です。

```cerune
type Point {
    x: f64,
    y: f64,
}
```

Ceruneでは、単に値をまとめられることに加えて、次を観測できる必要があります。

- ソース上でどの型とfieldが定義されたか
- 構築時にどのfieldが明示され、どのfieldへ既定値が使われたか
- field accessがどの型とfieldへ解決されたか
- aggregateがbackendでどのようなメモリ、local、レジスタ、命令へ分解されたか
- 型としての抽象化がどの変換段階で失われたか

## 合意した基本方針

最初のproduct typeは次の性質を持ちます。

- 型宣言には一般的な入口として`type`を使う
- 型は名前によって区別するnominal typeとする
- fieldは名前と確定した型を持つ
- 型定義とaggregate literalのfieldはカンマで区切る
- 末尾のカンマを許可する
- fieldは値の作成後に直接書き換えない
- `mut`はaggregate内部ではなく、束縛全体の再代入を許可する
- aggregateは言語の意味として値として扱う
- 物理的なコピー、共有、分解方法は言語仕様で固定しない
- 型名は同じファイルのtop-level全体から参照できる
- 型名と値名は別のnamespaceで管理し、field名は型ごとに管理する
- backendに依存しない型とfieldの意味はCerune IRより前に解決する
- aggregate literalの明示値はソース記述順、省略されたfieldの既定値はその後に型定義順で評価する
- memory layoutとABIはbackend lowering以降で決定する

構造体の一部を変えた新しい値を作る[更新式](product-updates.ja.md)も使えます。以下の通常の構築における既定値の規則は、元の値を指定しない場合に適用します。

## 構文

```text
type_definition :=
    "type" IDENT "{"
        field_definition ("," field_definition)* ","?
    "}"

field_definition :=
    IDENT ":" type ("=" expression)?

aggregate_literal :=
    IDENT "{"
        field_value ("," field_value)* ","?
    "}"

field_value :=
    IDENT ":" expression

field_access :=
    postfix "." IDENT
```

現在の実装では、fieldを一つも持たないproduct typeと空のaggregate literalを許可しません。型定義の`{}`を指して、少なくとも一つのfieldが必要だと診断します。

空の型には、値を持たない目印や状態を表す用途があります。しかし、Cには標準的な空structがなく、backendごとにゼロサイズ値の物理表現が異なります。必要な用途と観測方法を別に設計してから追加します。将来、空の型を許可する変更は、現在有効なプログラムの意味を変えません。

## 型定義

fieldの型は型定義で指定します。

```cerune
type Point {
    x: f64,
    y: f64,
}
```

値を作るたびにfieldの型を繰り返しません。

```cerune
point: Point = Point {
    x: 1.0,
    y: 2.0,
};
```

型定義内のfieldには、組み込み型、固定長配列、ユーザー定義型を指定できます。

```cerune
type Line {
    start: Point,
    end: Point,
}

type Path {
    points: [Point; 4],
}
```

fieldの型には`infer`を使用しません。型定義は値の使用場所に関係なく、確定した形を持つ必要があります。

```cerune
type Point {
    x: infer, // エラー
}
```

一方、aggregate literal自体から束縛の型を推論できます。

```cerune
point: infer = Point {
    x: 1.0,
    y: 2.0,
};
```

## 型のidentityと名前解決

同じfieldを持つ型でも、名前が異なれば別の型です。

```cerune
type Point {
    x: f64,
    y: f64,
}

type Velocity {
    x: f64,
    y: f64,
}
```

`Point`と`Velocity`の間に暗黙の変換はありません。

型定義はtop-level itemとして扱います。実行されるstatementへ型定義を混ぜません。ASTは将来の関数定義も扱えるように、概念上は次の形を持ちます。

```text
Program
  Item::TypeDefinition
  Item::Statement
```

型名は宣言順に依存せず、同じファイルのtop-level全体から参照できます。

```cerune
type Line {
    start: Point,
    end: Point,
}

type Point {
    x: f64,
    y: f64,
}
```

コンパイラは次の順に解決します。

1. top-levelの型名をすべて登録する
2. 各fieldの型を解決する
3. 値として無限サイズになる循環を検査する
4. 既定値を型検査する
5. 実行されるstatementを型検査する

名前は、役割ごとに別のnamespaceで管理します。namespaceとは、名前を登録して探すための「名前の箱」です。

- 型名は型namespaceへ登録する
- 束縛と将来の関数名は値namespaceへ登録する
- field名は、そのfieldを持つ型の中で管理する
- 同じscopeの同じnamespaceに、同名の定義を複数置くことはできない
- 型名と値名では、同じ綴りを使用できる

コンパイラは名前が書かれた場所から、どのnamespaceを探すか判断します。型指定の`Point`とaggregate literalを始める`Point`は型namespaceを探し、式の中の`point`は値namespaceを探します。

```cerune
type Point {
    x: f64,
}

point: Point = Point {
    x: 1.0,
};
```

型と値に同じ綴りを使うこともできますが、読む人が区別しやすい名前を選ぶことを推奨します。言語仕様として大文字・小文字による役割の制限は設けません。

名前参照は、意味解析で種類と識別子へ解決します。概念上は次の情報になります。

```text
type-ref Point -> TypeId 0
value-ref point -> BindingId 3
field-ref x -> FieldId 0
```

必要なnamespaceに名前がなく、別のnamespaceに同名の定義がある場合は、その違いを診断します。たとえば値として定義された`Point`を型の場所で使った場合、単に「見つからない」とせず、値は存在するが型が必要だと伝えます。

## 再帰的な型

値を直接含み続けるためサイズを決定できない型は、意味解析で診断します。

```cerune
type A {
    b: B,
}

type B {
    a: A,
}
```

将来、固定サイズの参照が導入された場合、参照を通した再帰型を許可するかは別に設計します。現在の判断は、将来の参照や再帰型を言語から排除するものではありません。

## 既定値

型の作者は、fieldへ明示的な既定値を定義できます。

```cerune
type Options {
    retries: i64 = 3,
    verbose: bool = false,
    timeout: f64,
}
```

既定値のないfieldはaggregate literalで必ず指定します。

```cerune
options: Options = Options {
    timeout: 10.0,
};
```

この構築では`retries`と`verbose`へ既定値を使用します。型ごとの暗黙のゼロ値は導入しません。

既定値には次の規則を適用します。

- fieldの型と一致する必要がある
- aggregateを構築するたびに適用する
- 明示された値があれば、そのfieldの既定値を使用しない
- 既定値の使用をCerune IRで構造化して記録する
- 最初の実装では、実行時の束縛や同じaggregateの別fieldへ依存しない式を扱う

最後の項目は最初の実装範囲です。将来扱える式を永久に制限する決定ではありません。

## aggregate literal

fieldは名前で指定するため、aggregate literalでの記述順は型定義順と一致しなくても構いません。

```cerune
point: Point = Point {
    y: 2.0,
    x: 1.0,
};
```

次を意味解析エラーにします。

- 存在しない型
- 存在しないfield
- 同じfieldの重複
- 既定値を持たないfieldの不足
- fieldの型と値の型の不一致

aggregate literalで明示されたfieldの式は、ソースに書かれた順番で評価します。その後、省略されたfieldの既定値を型定義に書かれた順番で評価します。明示されたfieldの既定値は評価しません。

評価結果は、名前解決済みの`FieldId`によって対応するfieldへ関連付けます。そのため、評価順、Cerune IRでfieldを決定的に表示する順序、backendが決める物理的な配置順は別の情報です。

Cerune IRは、実際の評価順と`FieldId`への対応を構造化して保持します。fieldの一覧は型定義順で決定的に表示できますが、その表示順へ式の評価を並べ替えてはいけません。これにより、将来、関数呼び出しや実行時エラーを含む式が追加されても、挙動が偶然のbackend実装へ依存しません。

## field access

field accessには`.`を使用し、入れ子にできます。

```cerune
print(point.x);
print(line.start.y);
```

field accessは、意味解析で型とfieldへ解決します。文字列としてfield名をbackendへ渡し、backend側で再解決することはしません。

`if`・`while` の条件と `match` の対象を読むとき、名前の直後の `{` は本文の始まりです。値を作ってすぐにフィールドを読むときは、下の例のように値を丸括弧で囲みます。

```cerune
if (Flags { enabled: true, }).enabled {
    print(true);
}
```

関数の引数、数値変換の引数、配列の要素、添字、スライスの両端では、対応する `)` または `]` が式の終わりを示します。例えば `if test(Flags { enabled: true }) && ready { ... }` の最初の `{` は `Flags` のフィールドを列挙し、`ready` の後の `{` は本文を始めます。

## 不変性と再代入

aggregateのfieldは作成後に直接書き換えません。

```cerune
point.x = 3.0; // エラー
```

`mut`な束縛は、aggregate全体を新しい値へ再代入できます。

```cerune
mut point: Point = Point {
    x: 1.0,
    y: 2.0,
};

point = Point {
    x: 3.0,
    y: point.y,
};
```

`mut`は保存されたaggregate自体へ外部から変更可能な権限を与える指定ではありません。現在の束縛へ別の同型の値を入れられることを示します。

## 値としての意味

aggregateを別の束縛へ渡しても、プログラムから見える共有された可変状態を作りません。

```cerune
mut a: Point = Point {
    x: 1.0,
    y: 2.0,
};

b: Point = a;

a = Point {
    x: 3.0,
    y: 2.0,
};

print(b.x); // 1.0
```

この意味を保てる限り、backendやruntimeは値を物理的にコピー、共有、分解できます。copy、move、borrow、参照同一性の具体的な仕組みは、必要な型と操作を設計するときに決めます。

## Cerune IR

Cerune IRは、少なくとも次の意味を保持します。

```text
TypeId
FieldId
TypeDefinition
FieldDefinition
Type::Named(TypeId)
Construct
FieldAccess
FieldValueOrigin
```

`TypeId`は型のidentityを、`FieldId`は型内で解決されたfieldを表します。どちらもcompilation-localで決定的な識別子とします。

テキスト表現は次の形で、実際の綴りをsnapshotで固定します。

```text
type %Point@0 {
  field %x@0: f64 = 0.0f64
  field %y@1: f64 = 0.0f64
}

%point@0: %Point@0 = construct %Point@0 {
  field %x@0 = 10.0f64 [explicit]
  field %y@1 = 0.0f64 [default]
}

print.f64 field %point@0.%x@0
```

`explicit`と`default`は表示上の注釈だけでなく、内部の構造化された情報として保持します。既定値を使用したfieldは、その既定値を定義したソース範囲とも関連付けます。

## backend lowering

Cerune IRでは、型名、field名、型、構築、field accessを保持します。次はbackend lowering以降で決定します。

- aggregate全体のサイズ
- fieldのoffsetとalignment
- padding
- メモリ、local、レジスタへの配置
- 値のコピーまたは共有方法
- ABI上の受け渡し方法

現在は、C struct、LLVMの名前付きaggregate、QBEの`alloc8`領域、WATのlinear memory、x86-64のstack、Cerune VMの構造化された値へ変換します。QBEでは`blit`、WATとx86-64ではfieldごとのload/storeにより値をコピーします。その違いは出力成果物で観測できます。

WAT、QBE、x86-64の現在の内部layoutでは、各scalar fieldへ8バイトの場所を割り当てます。これは外部ABIや将来のlayoutを固定する言語仕様ではありません。

Ceruneソースから物理layoutを固定する構文と、外部ABI互換性は今回の設計範囲に含めません。

## Secretとの関係

通常のユーザー定義型は、それだけで秘密を隠す安全境界にはなりません。

将来`Secret`をaggregateまたはfieldと組み合わせる場合、`Secret`のredactionと伝播規則が通常の観測規則より優先されます。`default`や`explicit`という出自は観測できても、秘密の値そのものを表示してはいけません。

```text
field token = <secret> [default]
```

aggregateを実装することと、`Secret`の最終的な構文や解除方法を決めることは別の作業です。

## 現在の実装範囲

現在、次の範囲を実装しています。

- `type`によるtop-levelの名前付きproduct type
- nominalな型identity
- 組み込み型、固定長配列、ユーザー定義型を持つfield
- 明示値と既定値によるaggregate構築
- field access
- aggregate全体の束縛と再代入
- 関数のparameterと戻り値としての値受け渡し
- 型名のfile-wideな解決
- 値として無限サイズになる型循環の診断
- Cerune IRでの型、field、構築、field access、値の出自
- bytecode、VM、すべてのbackendへのlowering
- 正常系、診断、各観測成果物のsnapshot
- 日本語と英語の仕様同期

`check`、Cerune IR、bytecode、VM、C、LLVM、WAT、QBE、Windows x86-64のすべてで同じ言語上の意味を扱います。正常系、診断、八つの観測成果物をtestで固定しています。

全体の`==`・`!=`と`print`も実装しています。[比較順と表示形式](aggregate-values.ja.md)を参照してください。

## 複数の値を返すタプル

[商と余りの例](../../examples/value_selection.ceru)では、`Division` に名前を付けることで呼出し側が各フィールドの役割を読めます。[桁を取り出す例](../../examples/tuple_bindings.ceru)では、呼出し側が必要な値に `(q, digit): = split_digit(123);` と名前を付けます。ここでは、同じ型の組合せを返す複数の関数で `(i64, u8)` を共有できます。

### 一度だけ評価した値から各要素を読む

1. パーサーはコンマを見て `(x)` と `(x,)` を読み取ります。式と型の各要素、分解時に書いた名前の位置を保存します。
2. [型引数を具体化](generic-functions.ja.md)するときに、型が左から同じ順に並ぶタプルを一つの積型にまとめます。例えば `(i64, u8)` のフィールドは `_0` と `_1` です。利用者が `type` で宣言した同名のフィールドには、元の型名と表示形式が残ります。
3. 分解する右辺をコンパイラが用意した変数（例えば `$unpack_0`）に一度だけ保存します。`_` だけのパターンでも右辺の出力や失敗を観測できます。入れ子は必要なフィールドを順に読み、各名前の位置に対応する束縛を作ります。`mut` を指定すると、取り出した名前に再代入できます。
4. HIR 以降は積型の生成、フィールドの読取り、比較、コピー、解放の処理を使います。出力には `(12, 51)` のように位置順の値が並びます。[保存した IR と VM](owned-routes.ja.md#タプルを保存して実行する) は型と各要素の対応を読込み時にも検査します。

タプルの分解は型と個数が合えば必ず成功します。[列挙値](sum-types.ja.md)の `Some { value: (key, _) }` では、選択肢が `Some` のとき、保存した対象の `value._0` を読みます。`key` の位置からこの読取りを追えます。分岐を選ぶ条件に使えるのは選択肢とガードです。タプルの個数や型が合わない場合はコンパイル時にその箇所を示します。

既存の変数への代入は一つずつ記述します。複数の代入先が同じ変数を指す場合や、途中で添字が範囲を外れた場合に、どの更新が残るかを記述順に追えるためです。

[配列の上限を変える試験](../../tests/dynamic_arrays.rs)では `([5, 6], 7)` の先頭に動的配列 `[i64]` を入れ、後ろの数だけを表示します。配列1個は16バイトです。

| 受け取り方 | 同時に保持する配列 | 必要な配列容量 |
| --- | --- | ---: |
| `pair: (_, n)` | 元の列挙値と `match` の対象 | 32 B |
| `pair: p` の後に `(_, n): = p;` | 上記に加えて `p` と分解時に保存する右辺 | 64 B |

両方とも十分な容量があれば `7` を表示します。上限がそれぞれ1バイト少ない場合、最初の書き方は対象をコピーするとき、二つ目は分解する右辺を保存するときに止まります。ここで比べたのは実行時に配列へ割り当てられる容量です。

Rust から構文木を読む場合は、v0.13.0 の `PatternField.binding` を `TuplePatternItem::Name(name, span)` または `TuplePatternItem::Tuple(pattern)` で受け取ります。従来の `binding_span` に当たる位置は `field.binding.span()` で読めます。

[文法と例](../reference/language.ja.md)と[型・評価順・停止位置の試験](../../tests/support/tuple_bindings.rs)を参照してください。

## 今後の検討項目

- 型の別名と、既存の型に新しい型名を付けて区別する方法
- フィールドを読み書きできるモジュールの指定
- 参照を介した再帰型と、その値の寿命
- メモリ上の配置と外部 ABI
- `Secret` の表現と、値を取り出したときの扱い

## 検証

積型の観測fixtureでは、既定値、値コピー、束縛全体の再代入、入れ子のfield accessを同じソースから各成果物へ変換します。関数境界のfixtureでは、product typeと入れ子の固定長配列をparameterと戻り値に使います。C、LLVM、Windows x86-64については、生成物を`clang`でも検査できます。WATとQBEの実行系がない環境では、構造化IRとsnapshotで生成結果を検査します。
