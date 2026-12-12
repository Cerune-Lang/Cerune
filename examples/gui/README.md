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
