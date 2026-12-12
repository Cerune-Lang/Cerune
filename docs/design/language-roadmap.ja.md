# Cerune のロードマップ

[English](language-roadmap.en.md) · [言語仕様](../reference/language.ja.md) · [Issue の整理案](issue-triage.ja.md) · [周辺プロジェクト](ecosystem.ja.md)

[最新の公開版](https://github.com/Cerune-Lang/Cerune/releases/latest)と [v0.8.0 の変更点](../distribution/v0.8.0-notes.ja.md)を確認できます。以降の版名は検討する順序の目安です。新しい構文、ABI、互換性の約束は、それぞれの設計レビューで決めます。

## 公開版で試せること

| 版 | 使い方 |
| --- | --- |
| [v0.3.0](../distribution/v0.3.0-notes.ja.md) → [v0.4.0](../distribution/v0.4.0-notes.ja.md) | プロジェクトに登録したアプリを名前で起動する。 |
| [v0.5.0](../distribution/v0.5.0-notes.ja.md) → [v0.6.0](../distribution/v0.6.0-notes.ja.md) | カウンタで試した Native アプリの配布手順を他のプロジェクトにも使う。計画、試験、梱包、展開後の SHA-256 と実行結果を照合する。 |
| [v0.7.0](../distribution/v0.7.0-notes.ja.md) | 依存先と権限を指定し、TCP で受け取ったデータを SQLite に保存する。配列の容量を予約し、引数でスライスを読む。対応する式の失敗を値で受け取る。 |

[パケット保存例](../../examples/sqlite)では、HIR・MIR・SSA・VM にそれぞれ同じ初期行を入れた DB と通信相手を用意します。受信した `00 FF 0D 0A`、コミット後の返信、保存した **2 行**のハッシュを比較します。DB ファイルの配置が異なっても行の内容を照合できます。

## v0.8.0 で試せること

[公開前の確認項目](../distribution/v0.8.0-readiness.ja.md) · [#456](https://github.com/Cerune-Lang/Cerune/issues/456)

1. 動的配列のフィールドを直接借りる。[Repolarium](https://github.com/Cerune-Lang/Repolarium) と [Symnexa の ELF 読取り](https://github.com/Cerune-Lang/Symnexa)で `std:bytes` の `find` と `starts_with` を使う。
2. [`extern "C"` と `std:ffi`](c-ffi.ja.md) で登録した C 関数を呼ぶ。引数、許可、途中まで処理した場合の失敗、解放を追う。
3. 同じリポジトリで libgit2 と [Git CLI の例](../../examples/repolarium/README.md)を照合する。失敗の後も次の登録先を調べられることを確かめる。

## 検証の順序

```text
v0.7.0  登録アプリ・依存先・権限・経路ごとの試験
    ↓
v0.8.0  C ABI・バイト列検索・Git 状態の読取り
    ↓
v0.9 候補  同じ接続を使い、イベントを順番に処理する
    ↓
v1.0 候補  公開 API の互換性と、最適化前後の一致を判定する
```

| 順 | 最初に試す例 | 次へ進む前に確認すること |
| --- | --- | --- |
| 1. [外部関数と標準モジュール](runtime-roadmap.ja.md) | テスト用の C 関数にバイト列を渡し、処理した長さを受け取る。 | 許可した関数だけを呼べる。失敗の位置・呼出し回数・解放回数を照合できる。 |
| 2. イベントと GUI | 同じボタンを 2 回押して閉じる。まず記録済みの入力、次に既存の GUI ツールキットで試す。 | 通知順、画面の値、スレッド、終了後の通知と解放を説明できる。 |
| 3. [互換性と最適化](compiler-roadmap.ja.md) | 前版のプロジェクトを再検査し、同じ入力で最適化前後の実行を比較する。 | 非最適化版をいつでも観測できる。変更点、移行方法、処理時間・最大メモリの増減を示せる。 |

検証は各段階で続けます。GUI の候補を比較する間も、型検査や最適化の実験を進められます。長期の[開発ツール、セルフホスト、研究の順序](compiler-roadmap.ja.md)は、先に検証が必要な技術から決めます。

## 変更ごとに残す記録

1. 小さな実行例、入力、許可した操作、期待する出力を用意する。観測の有無を切り替えても呼出し回数と結果が一致することを試す。
2. [各経路](owned-routes.ja.md)で同じ初期状態を用意する。正常時は戻り値・出力・更新内容、異常時は**停止理由・元の位置・停止までの出力**を照合する。未対応の経路と理由も記載する。
3. 変更した生成物からソースへたどる例、日英の説明、回帰テストを添える。配布時は[公開前の確認](../distribution/v0.8.0-readiness.ja.md)に従う。

[従来の機能別一覧と検証記録（v0.7.0 固定）](https://github.com/Cerune-Lang/Cerune/blob/v0.7.0/docs/design/language-roadmap.ja.md)
