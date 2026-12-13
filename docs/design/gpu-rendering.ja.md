# 同じ場面を CPU と GPU で描く

[English](gpu-rendering.en.md) · [描画と入力](gui.ja.md) · [Waves のソース](../../examples/gallery/waves.ceru)

水面を動かしてから断面と視点を変え、3 枚の PNG を保存します。各回の再描画で CPU と GPU の全画素を照合できます。通常起動と従来のキットでは CPU を使います。

## 試す

v0.10.0 の[配布キット](../distribution/compiler/README.md)には GPU 対応のネイティブ GUI が入っています。以下はソースから試す手順です。リポジトリの直下で次を実行します。出力先には新しいディレクトリを指定してください。

```sh
cargo build --release --locked
cargo build --release --locked --manifest-path tools/gui/native/Cargo.toml --features gpu --bin cerune-gui
```

Windows で Direct3D 12 を使う例です。

```powershell
tools/gui/native/target/release/cerune-gui.exe --renderer compare --gpu-api dx12 --observe --size 680x620 --smooth --replay examples/gallery/waves.txt --out target/waves-dx12 --program target/release/cerune.exe -- run-vm examples/gallery/waves.ceru
```

Linux では [GUI の準備](../../examples/gui/README.md)を済ませて Vulkan とフォントを指定します。macOS では API を `metal`、フォントを手元の TrueType ファイルに置き換えます。

```sh
tools/gui/native/target/release/cerune-gui --renderer compare --gpu-api vulkan --observe --size 680x620 --smooth --font /usr/share/fonts/truetype/dejavu/DejaVuSans.ttf --replay examples/gallery/waves.txt --out target/waves-vk --program target/release/cerune -- run-vm examples/gallery/waves.ceru
```

| 選択 | どの画素を使うか |
| --- | --- |
| `--renderer cpu`（既定） | CPU で描く。GPU の初期化は不要 |
| `--renderer gpu` | 指定した API で描いて読み戻す |
| `--renderer compare` | CPU と GPU の結果を比べ、許容範囲に入った GPU 画像を使う |

GPU を使う場合は `--gpu-api` が必須です。`--gpu-device hardware`（既定）は列挙された内蔵・外付け GPU の先頭を選びます。ソフトウェア実装で試す場合は `--gpu-device software` を明示します。該当機器がない場合はアプリ起動前に理由を表示します。描画時の失敗ではフレーム番号を添えて停止し、直前までの出力を保ちます。ウィンドウ、リプレイ、`--film 幅x高さ` に同じ指定を使えます。

## 命令から画素を追う

```text
アプリの gui-v1 → コマごとに読み取り → 配置と文字マスクを一度計算
                                      ↓
                      命令番号・切抜き範囲・図形・色・不透明度
                          ├─ CPU → 参照画素 ─────────────────┐
                          └─ 16×16 画素ごとの命令表          │
                             → 転送 → シェーダー → 読戻し → RGB 照合
```

[共通の描画命令](../../tools/gui/native/src/raster.rs)はコマ内の位置を 0 から数えます。文字列や部品が複数の図形になっても元の番号を持ちます。現在の gui-v1 から分かる出自はフレームと命令番号までです。比較中のイベント処理、設定保存、アプリ実行は各 1 回です。

[命令表](../../tools/gui/native/src/renderer/gpu/scene.rs)には各区画と重なる図形を受信順に登録します。[シェーダー](../../tools/gui/native/src/renderer/gpu/raster.wgsl)は 1 画素ずつ矩形、角丸、円、線、三角形、文字を判定し、各色を整数で合成します。`--smooth` は円と線を 1 画素の中心から縦横に ±¼ 画素ずらした 4 点で調べます。3D の投影結果も同じ図形で渡します。[wgpu 接続](../../tools/gui/native/src/renderer/gpu/device.rs)が担当するのは機器の選択、バッファ、転送、実行と読戻しです。将来、各 OS の API へ直接接続するときも、この命令表と比較処理を使えます。

`--observe` で標準エラーに次の記録が加わります。

| 行頭 | 読み取れること |
| --- | --- |
| `renderer-v1` | 実機名、機器の種類、API、ドライバー、シェーダーの SHA-256、許容値 |
| `raster-v1` | フレーム番号、再描画の通し番号、寸法、命令・マスク・出自の SHA-256、転送量、時間、比較結果 |

既定の許容値は 0 です。`--tolerance 1` なら RGB 各成分の差が 1 以内の画素を許します。完全一致、差がある画素数、最大差、許容値を超えた画素数をそれぞれ記録します。最初に許容値を超えた画素（超過がなければ最初の差）の座標、両色、そこに重なる可能性のある命令番号も追えます。許容値を超えると観測の有無にかかわらず停止します。

## Waves の実測

Windows の GeForce RTX 3070 で Native 版と同じ操作記録を使い、680×620、`--smooth` で測定しました。1 回の予備実行後に 5 回実行し、起動から PNG 保存と終了までの中央値を示します。右の 4 列は比較実行で毎回の初回描画を除いた 65 回の中央値です。単位はミリ秒です。

| 描画 | 起動から終了 | CPU 参照 | 転送 | 描画 | 読戻し |
| --- | ---: | ---: | ---: | ---: | ---: |
| CPU | 276 | — | — | — | — |
| Vulkan | 594 | 1.83 | 0.62 | 1.28 | 1.44 |
| Direct3D 12 | 730 | 1.89 | 1.70 | 2.54 | 2.72 |

2 API とも全 14 回の描画で画素差は 0 でした。各段階はホストで完了を待って測り、CPU 参照は図形ごとの処理時間の合計です。起動から終了の列は比較を切った値です。この大きさでは CPU が速く、転送と読戻しだけで CPU の描画時間を上回りました。Linux の配布試験は [ソフトウェア Vulkan](../../scripts/check-gui-gpu.cjs) で再計算します。Metal の実機性能は未計測です。

整数演算が収まるよう、GPU 版では端点・中心は −8191〜8191、半径は最大 8191、線幅は最大 8192、矩形の辺は最大 16384 画素です。1 コマで最大 262144 図形、区画への登録は合計 8388608 件、文字マスクは 32 MiB までです。画像用バッファには機器が許可するサイズも適用します。範囲を超えた場合は診断に従い、描画範囲か描画先を選び直してください。
