# 図形を描いて動かす

[English](README.en.md) · [ソース](counter.ceru) · [イベントと描画](../../docs/design/gui.ja.md)

リポジトリのルートで実行します。[配布版と作品ギャラリー](../gallery/README.md)

| サンプル | 操作 |
| --- | --- |
| [Ink](ink.ceru) | ドラッグして線を描く。Radial で同じ線を 30 度ずつ回転して 12 本に増やす。Clear で確認画面を開き、Keep drawing で戻るか Clear all で消す。消すと `array_empty::<Sample>()` で空に戻し、128 点分の枠を予約する |
| [Prism](cube.ceru) | 立方体を選んで方向キーで回す。Glass で面を表示し、スライダーで焦点距離を変える |
| [Orbit](orbit.ceru) | 再生を止めて1コマずつ確認し、再生間隔を保存する |
| [Counter](counter.ceru) | ボタンを押した回数と図を押した位置を確認する |

<img src="ink.png" width="42%" alt="12方向に描いた線"> <img src="prism.png" width="42%" alt="透視投影した立方体">

## 公開版で Studio を再生する

[配布試験](../../.github/workflows/compiler-archive-smoke.yml)では、同じ回のコンパイラと GUI を使います。コンパイラを PATH に加え、GUI のアーカイブと隣の `.sha256` を同じ場所に置きます。以下から自分の OS の手順を選びます。Linux arm64 ではファイル名の `x86_64` を `aarch64` に読み替えます。macOS では Apple Silicon 用のアーカイブを使います。Linux のキーボード処理には libxkbcommon と XKB 配列を使います。

```sh
# Linux x64
archive=cerune-gui-x86_64-unknown-linux-gnu.tar.gz
font=/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf
sha256sum -c "$archive.sha256"
```

```sh
# macOS Apple Silicon
archive=cerune-gui-aarch64-apple-darwin.tar.gz
font="/System/Library/Fonts/Supplemental/Arial.ttf"
shasum -a 256 -c "$archive.sha256"
```

照合に成功したら、新しいフォルダに展開して操作を再生します。

```sh
mkdir studio-test && tar -xzf "$archive" -C studio-test && cd studio-test
./cerune-gui --font "$font" --size 680x620 --settings studio.json \
  --replay gallery/studio.txt --out frames -- run gallery/studio.ceru
```

`frames/studio.png` と `frames/night.png` に昼と夜の画面が残り、`studio.json` の `studio.night` が 1 になります。CI は同じ操作を新しい保存先で `--observe` 付きでも再生し、PNG と設定を照合します。Windows x64 は ZIP 版で同じ操作を試します。Linux と macOS のアーカイブには GUI と作例を収録し、フォントは実行時に選びます。

## Linux と WSL 2 で再生・表示する

この開発版の `cerune-gui` で、[Ink の操作](ink.txt)を再生します。リポジトリのルートで次のコマンドを実行してください。Rust と、画面で使う文字を収録した信頼できる TrueType フォントを用意します。出力先には新しいディレクトリ名を指定します。

Ubuntu ではビルドに `libxkbcommon-dev`、次のテストに `xkb-data` と `fonts-dejavu-core` を使います。

```sh
cargo build --locked --bin cerune
cargo build --locked --manifest-path tools/gui/native/Cargo.toml --bin cerune-gui
export CERUNE="$PWD/target/debug/cerune"
export CERUNE_GUI_TEST_FONT=/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf
tools/gui/native/target/debug/cerune-gui --font "$CERUNE_GUI_TEST_FONT" \
  --size 520x590 --observe --replay examples/gui/ink.txt --out target/ink-linux \
  -- run examples/gui/ink.ceru
cargo test --locked --manifest-path tools/gui/native/Cargo.toml
```

最初の `save` で12方向に広がる線を `ink.png` に、チェックを外した後の線を `single.png` に保存します。Linux 版はメモリ上で描画するため、ディスプレイのない環境でも動きます。

Wayland が使える環境では、上のビルドと環境変数を使って [Counter](counter.ceru) を開けます。

```sh
tools/gui/native/target/debug/cerune-gui --display wayland --font "$CERUNE_GUI_TEST_FONT" \
  --size 400x380 --observe -- run examples/gui/counter.ceru
```

**Add one** をクリックし、続けて Enter を押すと表示が 2 になります。ウィンドウの大きさを変え、端末に `event R target 0` が出ることを確認します。**Close** で終了します。X11 を使う場合は `--display wayland` を `--display x11` に替えます。WSL 2 で対話表示するには WSLg などの接続先が必要です。

## macOS で再生・表示する

Rust と Xcode Command Line Tools を用意します。開発版で Ink の操作を再生し、次に Counter を開きます。フォントは手元の TrueType ファイルに変更できます。出力先に新しいディレクトリ名を指定します。

```sh
cargo build --locked --bin cerune
cargo build --locked --manifest-path tools/gui/native/Cargo.toml --bin cerune-gui
export CERUNE="$PWD/target/debug/cerune"
export CERUNE_GUI_TEST_FONT="/System/Library/Fonts/Supplemental/Arial.ttf"
tools/gui/native/target/debug/cerune-gui --font "$CERUNE_GUI_TEST_FONT" \
  --size 520x590 --replay examples/gui/ink.txt --out target/ink-mac \
  -- run examples/gui/ink.ceru
tools/gui/native/target/debug/cerune-gui --font "$CERUNE_GUI_TEST_FONT" \
  --size 400x380 --observe --display appkit -- run examples/gui/counter.ceru
```

**Add one** をクリックして Enter を押すと表示が 2 になります。終了するときは **Close** を押します。CI で確認する項目は[入力と表示の設計](../../docs/design/gui.ja.md)に記載しています。

## Windows で直接描く

Rust で2つの実行ファイルを作ります。実行時に使うのは Cerune と Windows の標準 API です。

```powershell
cargo build --locked --bin cerune
cargo build --locked --release --manifest-path tools/gui/native/Cargo.toml
$env:CERUNE = (Resolve-Path target/debug/cerune.exe).Path
$gui = "tools/gui/native/target/release/cerune-gui.exe"
& $gui --size 560x650 -- run examples/gui/cube.ceru
```

次のコマンドはウィンドウを開かず、[手描きの操作](ink.txt)を再生します。保存先には新しいディレクトリ名を指定してください。最後のテストは4例を HIR・MIR・SSA・VM で実行し、同じ端末で PNG を照合します。

```powershell
& $gui --observe --size 520x590 --replay examples/gui/ink.txt --out target/ink -- run examples/gui/ink.ceru
cargo test --locked --manifest-path tools/gui/native/Cargo.toml
```

`$env:CERUNE_GUI_LINKER = (Get-Command clang.exe).Source` も設定すると、`build native` で作った実行ファイルを同じ試験に加えます。

[立方体の操作](cube.txt)も同様です。[Orbit の操作](orbit.txt)では保存を試すため、最初の `--` の前に `--settings target/orbit.json` を加えます。

生成 C・LLVM・直接 ASM・QBE・WAT も比較するときは Clang と QBE 1.3 を用意し、下の QBE のパスを変更します。[比較スクリプト](../../scripts/check-gui-generated.ps1)は新しいディレクトリに生成物を残し、各画像の SHA-256 を HIR の結果と照合します。

```powershell
cargo build --locked --manifest-path experiments/wat_host/Cargo.toml --target-dir target/wat-host
./scripts/check-gui-generated.ps1 -Qbe C:/tools/qbe.exe -WatHost target/wat-host/debug/cerune-wat-host.exe
```

## ブラウザでボタンを2回押す

リポジトリのルートで Node.js 22 以降と Google Chrome を使います。ビルドした実行ファイルのパスを環境変数 `CERUNE` に設定するか、`cerune` を PATH に登録してください。最後の行が新しいウィンドウを開きます。

```sh
cargo build --locked --bin cerune
npm ci --prefix tools/gui --ignore-scripts
node tools/gui/host.mjs -- run examples/gui/counter.ceru
```

「Add one」を2回押すと 0 → 1 → 2、図を押すと点がその位置に移動します。「Close」で終了します。キーボードでは Tab で選び、Enter で操作します。図の Enter は中央を選びます。

録画やウィンドウを使わず、次の入力をファイルに LF で保存して標準入力へ渡すこともできます。

```text
A
1
A
1
Q
```

`cerune run examples/gui/counter.ceru` に渡すと、標準出力には3枚の画面が届きます。各画面の `[13,` で始まる行の2番目の数が順に 0、1、2 です。各入力の最後にも LF を付けます。

## 動く図を一コマずつ見る

[Orbit](orbit.ceru) は1画面ごとに次の描画を予約します。図を選んで方向キーを押すと一時停止してコマを移動します。スライダーで間隔を選び、Save interval を押して、もう一度起動してみましょう。

```sh
node tools/gui/host.mjs --settings target/orbit.json -- run examples/gui/orbit.ceru
```
