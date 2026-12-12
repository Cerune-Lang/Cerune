# Cerune 作品ギャラリー

[English](README.en.md) · [まずボタンを作る](../gui/README.md) · [測定記録](../../docs/distribution/v0.9.0-readiness.ja.md)

[![光源の向きと環の影を計算した惑星](images/planet.png)](print.ceru)

[8K の原寸 PNG](https://github.com/Cerune-Lang/Cerune/releases/download/v0.9.0/cerune-planet-8k.png) · [4K のジュリア集合](https://github.com/Cerune-Lang/Cerune/releases/download/v0.9.0/cerune-julia-4k.png)

## 動かしてみる

Windows x64 では [v0.9.0](https://github.com/Cerune-Lang/Cerune/releases/tag/v0.9.0) のコンパイラを PATH に加え、同じ版の `cerune-gui-x86_64-pc-windows-msvc.zip` を展開します。展開先で次の例を試せます。高密度の作例は Native ビルドを推奨します。ビルドには Clang と Windows SDK が必要です。

```powershell
$env:CERUNE = (Get-Command cerune.exe).Source
.\cerune-gui.exe --size 680x620 --settings studio.json -- run gallery/studio.ceru
$clang = (Get-Command clang.exe).Source
cerune build native gallery/waves.ceru --target x86_64-pc-windows-msvc --linker $clang -o waves
.\cerune-gui.exe --size 680x620 --program .\waves\program.exe --
```

| ソース | 操作と見どころ |
| --- | --- |
| [Bloom](bloom.ceru) | Twist で枝の角度を変えると、再帰で描く8枚の花弁がほどける |
| [Tides](tides.ceru) | Play を押して上下にドラッグ。三次ベジェ曲線を5,184粒が流れる |
| [Solstice](solstice.ceru) | 環の傾きを変え、惑星を選択して左右キーで光源を回す |
| [Waves](waves.ceru) | 方向キーで位相と視点を動かす。Section で波面の断面を読む。[動画](images/waves-motion.png) |
| [Skip](skip.ceru) | Play を押し、画面をクリックするか左右キーで光を打ち返す。[動画](images/skip-motion.png) |
| [Studio](studio.ceru) | 実測した描画時間のグラフに題名を付け、昼と夜のテーマを切り替えて保存する |

<img src="images/bloom.png" width="47%" alt="再帰の花"> <img src="images/tides.png" width="47%" alt="流線">

<img src="images/solstice.png" width="47%" alt="動く光源"> <img src="images/waves.png" width="47%" alt="波面と断面">

<img src="images/skip.png" width="47%" alt="光を打ち返すゲーム"> <img src="images/night.png" width="47%" alt="夜のグラフ">

## 静止画を作る

[print.ceru](print.ceru) に幅、高さ、縦横の標本数、絵の番号（0 は惑星、1 はジュリア集合）を渡します。次の例は各画素の中心から上下左右に1/4画素ずらした4点を計算して RGB を平均します。幅と高さは最大7680×4320、幅は高さの3倍まで、標本数は各軸1〜4です。

```powershell
cerune build native gallery/print.ceru --target x86_64-pc-windows-msvc --linker $clang -o pixels
.\cerune-print.exe .\pixels\program.exe 1920 1080 2 0 planet.png
.\cerune-print.exe .\pixels\program.exe 3840 2160 2 1 julia.png
```

![固定小数点で反復計算したジュリア集合](images/julia.png)

信頼できるプログラムと新しい保存名を指定してください。出力ツールは32行ごとに新しい一時フォルダを指定してプログラムを起動します。各回で渡す順は幅、高さ、先頭行、行数、標本数、絵の番号です。アプリは `tile.rgb` に左上から RGB 各1バイトを書きます。全行の長さを確認してから PNG を公開します。

## ブラウザと再生

リポジトリのルートで Node.js と Chrome を使う例です。各作品の同名の txt は Windows での操作手順です。[再生と PNG の作り方](../gui/README.md)も参照してください。

```sh
npm ci --prefix tools/gui --ignore-scripts
node tools/gui/host.mjs --observe -- run examples/gallery/bloom.ceru
```
