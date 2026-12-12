# ボタンを2回押す

[English](README.en.md) · [ソース](counter.ceru) · [イベントと描画](../../docs/design/gui.ja.md)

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

### Qt Widgets で表示する

Python 3.12 または 3.14 と Node.js 22 以降を使います。Qt のウィジェットと QPainter が画面を描きます。Ubuntu の画面を使わない試験では `libegl1`、`libgl1`、`libxkbcommon0`、`fonts-dejavu-core` をインストールします。

```sh
python -m venv target/gui-qt
```

PowerShell では `target/gui-qt/Scripts/Activate.ps1`、Linux では `. target/gui-qt/bin/activate` で環境を有効にします。コンパイラは先ほどと同じく `CERUNE` で指定します。

```sh
python -m pip install --only-binary=:all: -r tools/gui/requirements.txt
node tools/gui/host.mjs --backend qt --settings target/orbit.json -- run examples/gui/orbit.ceru
```

`CERUNE_PYTHON` に仮想環境の Python 実行ファイルを指定すると、`node --test tools/gui/motion.test.mjs` で Qt も検査します。`GUI_PREVIEW=1` で実行した場合は、画面に出さずに描いたテスト用ウィジェットを `target/gui-preview/orbit-qt.png` に保存します。
