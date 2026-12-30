# テストの担当と CI の所要時間

[English](ci.en.md) · [テストで何を比べるか](verification.ja.md) · [開発手順](../../CONTRIBUTING.md) · [CI の定義](../../.github/workflows/ci.yml)

## 公開版でアプリを試す

[setup-cerune](https://github.com/Cerune-Lang/setup-cerune/tree/24c96657c764d3f2a61749d9f3815464ad10cae2) に版を指定すると、[キットのサイズと SHA-256](https://github.com/Cerune-Lang/setup-cerune/blob/24c96657c764d3f2a61749d9f3815464ad10cae2/kits.json) を照合し、`cerune` を PATH に加えます。[Luve](https://github.com/Cerune-Lang/Luve/blob/604557e2fcc17d518df8e78e7a99ec311310df1d/.github/workflows/check.yml) と Paletta は v0.12.0 のコンパイラと Linux 用の監督プログラムで4経路を比較します。[Ribuné](https://github.com/Cerune-Lang/Ribune/pull/21) は同じソースを v0.11.0 と v0.12.0 の両方でビルドします。[Action の試験](https://github.com/Cerune-Lang/setup-cerune/actions/runs/50625197002)には Linux arm64 と macOS Apple Silicon も含みます。

各リポジトリの直前の PR とキット切替えの PR で、同じ名前のジョブを各1回比較しました。時間はジョブの開始から終了までです。上から5プロジェクトの9ジョブでは、Cerune 本体のビルドが9回から0回になり、合計が 2,751 秒から 2,011 秒へ約27%短縮しました。並列ジョブの合計なので、利用者が待つ時間は実行順や空き状況でも変わります。

| プロジェクトと実行記録 | Windows x64（秒） | Linux x64（秒） |
| --- | ---: | ---: |
| Luve [前](https://github.com/Cerune-Lang/Luve/actions/runs/49974082170)・[後](https://github.com/Cerune-Lang/Luve/actions/runs/50625529756) | 192 → 54 | 127 → 28 |
| Paletta [前](https://github.com/Cerune-Lang/Paletta/actions/runs/49973324566)・[後](https://github.com/Cerune-Lang/Paletta/actions/runs/50625510723) | 174 → 46 | 109 → 38 |
| Sashimi `objects` [前](https://github.com/Cerune-Lang/Sashimi/actions/runs/50608037341)・[後](https://github.com/Cerune-Lang/Sashimi/actions/runs/50625488414) | 123 → 50 | 58 → 14 |
| Symnexa `cerune-pc32` [前](https://github.com/Cerune-Lang/Symnexa/actions/runs/50608923368)・[後](https://github.com/Cerune-Lang/Symnexa/actions/runs/50625464680) | — | 160 → 43 |
| Ribuné [前](https://github.com/Cerune-Lang/Ribune/actions/runs/50612832824)・[後](https://github.com/Cerune-Lang/Ribune/actions/runs/50625418634) | 1068 → 1029 | 740 → 709 |
| Cisa [前](https://github.com/Cerune-Lang/Cisa/actions/runs/50012816849)・[後](https://github.com/Cerune-Lang/Cisa/actions/runs/50625551783) | — | 13 → 10 |
| LiseOS [前](https://github.com/Cerune-Lang/LiseOS/actions/runs/49448452568)・[後](https://github.com/Cerune-Lang/LiseOS/actions/runs/50625764246) | — | 84 → 86 |

Symnexa は以前、リンカとコンパイラを同じステップでビルドしていました。残る8ジョブでコンパイラと監督プログラムの準備時間を足すと、799秒から10秒になりました。Cisa、LiseOS と Sashimi の通常の `test` は従来からキットを使っています。例えば Sashimi の `test` は Windows で71秒から80秒、Linux で18秒から43秒に増えました。実行機やキャッシュの影響を含むため、次の更新でも同じジョブを比較します。

## PR で Mac を使う条件

通常 CI と配布試験は同じ[判定プログラム](../../scripts/macos-impact.cjs)を実行します。各ワークフローの Summary に実行理由と判定結果が残ります。

| 変更または実行のきっかけ | macOS の通常 CI | アーカイブのビルドと展開試験 |
| --- | --- | --- |
| PR の全ファイルが確認済みの一覧に該当 | 省略 | Linux 2対象と Windows |
| macOS、共通コード、依存物、CI 設定、未知のパスを含む PR | 実行 | 上の3対象と Apple Silicon |
| `master` の更新 | 実行 | 週次に検査 |
| 水曜の定期実行、各ワークフローの手動実行 | CI は全項目 | Release は全4対象 |
| リリースタグの push | Release から同じコミットの CI を実行 | 全4対象 |

たとえば計測スクリプトと説明文を変更する [#725](https://github.com/Cerune-Lang/Cerune/pull/725) は省略候補です。WAT を変更する [#724](https://github.com/Cerune-Lang/Cerune/pull/724) は Mac でも実行します。Unix 共通の入出力や、モジュールの試験が読む文書も検査対象です。

判定には GitHub が試験するマージコミットと両親の ID を使います。取り込み先との差分をすべて読み、改名は旧パスと新パスの両方を調べます。ID の不一致、差分の取得失敗、空の差分、512 パスまたは 1 MiB を超える差分一覧、シンボリックリンクがあれば全検査を選びます。新しい省略候補を加えるときは、Mac のビルド・試験・配布物からの参照を調べ、混在時の例も[テスト](../../scripts/macos-impact.test.cjs)に追加します。

Mac でも調べたい PR には次の push の前に `ci:macos` ラベルを付けます。再実行には元のイベントのラベルが使われます。週次の開始予定は通常 CI が水曜 03:23 UTC、Release が 04:41 UTC です。

## テストを追加する

```text
tests/*.rs を追加
  ├─ Linux     担当を1つ決める。Lean は専用ジョブ
  ├─ Windows   担当を決めるか、対象外とする理由を記す
  └─ macOS     Apple Silicon で core・SSA 再生・C・WAT・AppKit を順に試す
                  ↓
      担当表を検査 → 各ジョブを実行 → ci-gate が全グループの成功を確認
```

たとえば、Native のオブジェクト生成は `native` が担当します。Native の生成物で SQLite に書き込み、TCP で返信する試験は `cross-io` が担当し、同じジョブの他のリンク処理が終わってから実行します。Windows の `cross-io` と `core` では、同じ実行機で別々のデータベースへの書き込みが重なりにくいよう、ジョブごとに `sqlite` の試験を1件ずつ実行します。

[パケット保存の試験](../../tests/sqlite/project.rs)では、アプリが4バイトを受け取り、`INSERT` と `COMMIT` を終えてから同じ4バイトを返します。[PR #750](https://github.com/Cerune-Lang/Cerune/pull/750) の統合後、Windows の `core` で返信を待つテスト側に受信タイムアウト（エラー 10060）が発生しました。実行順を変えた後も、[通信の制限時間は5秒](../../src/project/tcp_fixture.rs)のまま、返信、ゼロ除算の停止位置、停止前の標準出力、`packets` 表の内容を照合します。

1. [CI の定義](../../.github/workflows/ci.yml)に対象を追加します。新しい最上位ジョブには `ci-gate.needs` への追加も必要です。
2. 下のコマンドで割当を確認します。Linux のサニタイザー、Windows の QBE、macOS の WAT は専用の設定でも同じ対象を検査します。
3. 外部ツールが必要な場合はセットアップと実行ログも確認します。Cargo の `ignored` 件数と、専用ステップで実行した試験名を照らし合わせます。

```sh
node scripts/check-ci-linux-coverage.cjs
node scripts/check-ci-windows-coverage.cjs
node scripts/check-ci-macos-coverage.cjs
node --test scripts/check-ci-gate.test.cjs scripts/check-ci-macos-coverage.test.cjs scripts/ci-timing.test.cjs
```

`master` の必須チェックは `rust`、`ci-gate`、`Dependency Review` です。[配布試験](../distribution/compiler/README.md)は選択した全対象のコンパイラと GUI、子プロセス用ランタイム2対象を検査します。正式タグで公開処理まで進みます。

GUI の変更は Linux のブラウザ用ホスト・Weston・X11、Windows の画素バッファ、macOS の非表示の AppKit ウィンドウで確認します。[アーカイブの試験](../distribution/compiler/README.md)では、展開した GUI で Studio の操作を再生します。

Windows では `ssa-replay` が SSA の作例に続いて [GUI の 7 作例](../../tools/gui/native/tests/replay.rs)を再生します。両方に SQLite を有効にした同じ `cerune.exe` を使い、GUI ホストは従来どおり最適化レベル 0 でテストします。操作記録と画素を HIR、観測ありの HIR、MIR、SSA、VM、Native で照合します。Native のリンクには Clang を使います。

[PR #765](https://github.com/Cerune-Lang/Cerune/pull/765) では、`core` の開始から GUI の再生試験までに約 12 分かかり、再生中にジョブの上限 15 分に達しました。同じ実行で `ssa-replay` は 5 分 33 秒でした。試験の担当を移した後は、成果物 `windows-ssa-replay-observations` の `windows-gui.log` で作例名を探します。`GUI replay` が開始、`GUI elapsed` が各作例の照合を終えるまでの時間です。

## SSA の作例ごとの実行時間を調べる

`ssa-replay` では [実行できる作例](../../tests/ssa_executor.rs) を並行して比較します。同時に扱う件数は Rust が見積もった並列数と 4 のうち小さい方です。見積もりが得られないときは 1 件ずつ処理します。各作例の中では HIR・MIR・SSA・VM の順に実行結果を照合します。

同じ作例名で `SSA comparison`（開始）と `SSA elapsed`（成功）または `SSA failed`（失敗）を照合すると、処理にかかった時間が分かります。失敗した場合も残りの作例を調べてから、最初の失敗を報告します。手元では次のコマンドでログを確認できます。

```sh
cargo test --locked --features sqlite --test ssa_executor all_runnable_examples_match_hir_mir_and_vm -- --nocapture
```

## Windows でリンクが時間切れになったとき

[Windows の Native 試験](https://github.com/Cerune-Lang/Cerune/actions/runs/49829896347/job/153534752516)では、4 件が最初のリンクで 30 秒を超えました。いずれも生成プログラムの起動前です。

[Windows の core 試験](https://github.com/Cerune-Lang/Cerune/actions/runs/49990322520/job/154092501140)でも、LLVM のファイル入出力を試す最初の 4 件で Clang のビルドが時間切れになりました。後続の 3 件は成功しました。

`core`、`native`、`cross-io` では、並列試験の前に小さな C プログラムを 1 本ビルドして実行します。`Check the first Clang link` のログにコンパイルとリンクの所要時間がミリ秒で残ります。この準備には 3 分の上限があります。準備に成功してから個々のリンクが時間切れになった場合は、該当テストの入力とログを確認します。LLVM のファイル入出力試験で使うビルドと Native 試験のリンクには、それぞれ 30 秒の上限があります。

## Mac の待ち時間を確認する

[PR #535](https://github.com/Cerune-Lang/Cerune/actions/runs/49259764206) の Apple Silicon では、SSA 再生の開始まで 3 時間 54 分 42 秒、実行には 5 分 53 秒かかりました。現在は `macos-26` を 1 台確保して 4 組の試験を順に実行します。準備と通常のビルド結果を再利用し、SSA 再生は従来のテスト用最適化レベル 1 を使います。一つの組が失敗しても残りを試し、組ごとのログを保存します。1 台で処理するため、空いている時間帯には並列実行のほうが早い場合があります。

Mac を使う PR では、通常 CI に 1 台、[配布試験](../distribution/compiler/README.md)の作成と展開に各 1 台を使います。対象外の PR では 3 件とも省略できます。

[PR #547 の通常 CI](https://github.com/Cerune-Lang/Cerune/actions/runs/49387919329/job/152003939429) では、Mac 1 台の割当てに 2 分 13 秒、4 組の実行に 11 分 54 秒かかりました。並行する他の OS を含む通常 CI 全体は 1 時間 5 分 42 秒です。混雑度とジョブ数が異なるため、#535 との時間差には実行機の空き状況も影響します。

[同じ PR の配布試験](https://github.com/Cerune-Lang/Cerune/actions/runs/49387919163/job/152026922039)では、Mac が割り当てられる前にジョブが取り消されました。再試行するときは Actions で対象コミットと注記を確認します。実行機名が空でステップが 0 件なら、その試験は未実行です。実行済みのステップがある場合はログで失敗した処理を特定します。

## 実行中や取消後のジョブを調べる

GitHub CLI で Cerune の Actions を読める環境で、通常 CI や Release の実行 ID を指定します。

```sh
node scripts/ci-timing.cjs --queue 52319424936
```

`--queue` は 1 回の要求で最大 25 件を読みます。[4 回の試行がある例](https://github.com/Cerune-Lang/Cerune/actions/runs/52335559770)では 100 件ずつの取得で HTTP 502 が返り、25 件ずつで全 112 件を確認できました。途中で総件数が変わった場合や、欠落・ジョブ ID の重複がある場合はエラーを表示します。

JSON の `jobs` で、同じジョブ名の初回と再試行を `attempt` ごとに追えます。`runnerReported` は GitHub に実行機名が記録されているかを示します。割当て待ちでもジョブの開始時刻が作成時刻と同じになることがあるため、`elapsedSeconds` は作成から次の時点までを秒で示します。

| `until` | 計測を終える時点 |
| --- | --- |
| `first-step` | 最初に実行したステップの開始。実行機上の準備時間も含みます。 |
| `completion` | ステップの開始記録がないままジョブが終了した時刻。`conclusion` で取消やスキップを確認できます。 |
| `cutoff` | ステップの開始記録がない進行中のジョブについて、一覧を取得し終えた時刻。端末の時計を使います。 |

再試行では、前回成功したステップの時刻が新しいジョブの作成時刻より前になることがあります。時刻の逆転や欠落、ジョブのスキップは `elapsedSeconds` が `null` になります。`createdAt` と `endAt` で元の時刻を確認できます。

## 所要時間を比較する

GitHub CLI で Cerune の Actions を読める環境を使います。[集計スクリプト](../../scripts/ci-timing.cjs)に同じイベントで起動し、初回に成功した通常 CI の実行 ID を2つ渡します。実行したジョブと省略したジョブの両方が一致する組を選びます。結果の時間は秒単位です。

Mac を省略した PR では、判定と `ci-gate` の成功を確かめ、`skipped` にジョブ名を記録します。所要時間の合計と待ち時間の中央値は実行したジョブから求めます。

```sh
gh run list --repo Cerune-Lang/Cerune --workflow ci.yml --status success
node scripts/ci-timing.cjs BEFORE_ID AFTER_ID
```

| 項目 | 読み方 |
| --- | --- |
| `wall` | ワークフロー作成から最終更新まで。実行開始を待つ時間も含む |
| `jobSeconds` | 各ジョブで開始から完了までにかかった秒数の合計。並行していた時間も個別に足す |
| `medianWait` | 各ジョブの作成から開始までの秒数の中央値。後から作成される `ci-gate` も自身の作成時刻から測る |
| `longest` | 開始から完了までが最も長いジョブ。個々の処理は Actions のステップで確認する |

通常 CI は PR 番号ごと、または `master` のブランチ名ごとに最新の実行を優先します。たとえば、PR 2 本を続けて統合した場合、2 本目の統合後に両方の変更をまとめて検査します。途中で取り消された実行は未検証として扱います。配布物の作成と正式タグの検査は専用の Release が担当します。比較にはジョブ名が一致する実行を使い、同時に動いた他のワークフローも記録してください。

[旧版の CI](https://github.com/Cerune-Lang/Cerune/actions/runs/49382363391) では、試験が取り消された後も集計用の実行機を待ち、次の `master` が開始待ちになりました。[GitHub は取消時にもジョブの条件を評価します](https://docs.github.com/en/actions/reference/workflows-and-actions/workflow-cancellation)。そこで `master` の実行を取り消すときは `ci-gate` も止めます。通常のテスト失敗では集計を続けます。PR の `ci-gate` が省略を認めるのは、判定が成功して `skip` を返したときの `macos-backends` だけです。判定の欠落、失敗、取消があればログで原因を調べます。

## 依存物を再利用する

Linux、Windows、macOS の各テストで [rust-cache](https://github.com/Swatinem/rust-cache) を使います。保存するのは `master` の Linux・Windows の `core` と macOS のジョブです。ほかのジョブと PR は読み込む側です。Cerune 本体は作業中のソースからビルドします。再利用の有無は `Reuse Cargo dependencies` のログで確認できます。

使い切りのランナーでは Rust の増分ビルドを切り、行番号を残します。デバッグ時のアサーションとオーバーフロー検査は有効です。キャッシュを作り直す場合は `shared-key` の版を上げ、初回と次回を測ります。

## PR #464 の計測例

各回とも同じ30ジョブを実行しました。単位は秒です。変更後の master で初めて依存物をキャッシュに保存しました。

| 実行 | 全体 | ジョブの合計 | 待ち時間の中央値 | Windows native | Windows cross-io |
| --- | ---: | ---: | ---: | ---: | ---: |
| [PR #463](https://github.com/Cerune-Lang/Cerune/actions/runs/48973042739) | 1777 | 9229 | 660.5 | 664 | 194 |
| [PR #464](https://github.com/Cerune-Lang/Cerune/actions/runs/48979850593) | 940 | 7831 | 4.5 | 338 | 279 |
| [master f195d4cd](https://github.com/Cerune-Lang/Cerune/actions/runs/48976081626) | 1181 | 9046 | 3 | 907 | 151 |
| [master 8684c491](https://github.com/Cerune-Lang/Cerune/actions/runs/48981657662) | 812 | 8030 | 2 | 310 | 432 |

PR #463 の実行中にはほかの push の検査も動いていました。順番待ちと実行機の速度が毎回異なるため、全体の時間とジョブの合計を併せて見ます。Native の SQLite 試験を cross-io に移した効果は、Windows の右2列を足すと確認できます。

両 PR の core、native、cross-io、cross-runtime で Cargo のテスト名を照合しました。成功件数は Linux が1,605件から1,609件、Windows が1,334件から1,338件になりました。浮動小数点の読取りを HIR・MIR・SSA・VM で1件ずつ実行し、Native のサンプルと異常停止の検査も個別に実行するため、各 OS で4件増えました。ignored の件数は Linux が20件、Windows が18件のままです。

```sh
node scripts/ci-timing.cjs 48976081626 48981657662
```
