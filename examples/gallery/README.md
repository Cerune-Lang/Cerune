# Cerune 作品ギャラリー

[English](README.en.md) · [まずボタンを作る](../gui/README.md) · [測定記録](../../docs/distribution/v0.9.0-readiness.ja.md)

[![光源の向きと環の影を計算した惑星](images/planet.png)](print.ceru)

[8K の原寸 PNG](https://github.com/Cerune-Lang/Cerune/releases/download/v0.9.0/cerune-planet-8k.png) · [4K のジュリア集合](https://github.com/Cerune-Lang/Cerune/releases/download/v0.9.0/cerune-julia-4k.png)

## 動かしてみる

Koi と Armillary は v0.9.1 の公開候補で追加した作例です。Windows・Linux・macOS で候補版を試す場合は、[同じ版のコンパイラと GUI を用意する手順](../gui/README.md)から始めます。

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
| [Koi](koi.ceru)（開発版） | 水面を押して波紋を移動。Play で泳ぎ、左右キーで1画面ずつ進む・戻る。[動画](images/koi-motion.png) |
| [Bloom](bloom.ceru) | Twist で枝の角度を変えると、再帰で描く8枚の花弁がほどける |
| [Tides](tides.ceru) | Play を押して上下にドラッグ。三次ベジェ曲線を5,184粒が流れる |
| [Solstice](solstice.ceru) | 環の傾きを変え、惑星を選択して左右キーで光源を回す |
| [Waves](waves.ceru) | 方向キーで位相と視点を動かす。Section で波面の断面を読む。[動画](images/waves-motion.png) |
| [Skip](skip.ceru) | Play を押し、画面をクリックするか左右キーで光を打ち返す。[動画](images/skip-motion.png) |
| [Studio](studio.ceru) | 実測した描画時間のグラフに題名を付け、昼と夜のテーマを切り替えて保存する |

<img src="images/bloom.png" width="47%" alt="再帰の花"> <img src="images/tides.png" width="47%" alt="流線">

<img src="images/solstice.png" width="47%" alt="動く光源"> <img src="images/waves.png" width="47%" alt="波面と断面">

<img src="images/skip.png" width="47%" alt="光を打ち返すゲーム"> <img src="images/night.png" width="47%" alt="夜のグラフ">

### Koi · 水面を動かす（開発版）

[![錦鯉と睡蓮。静止画を選ぶと動画を2回再生](images/koi.png)](images/koi-motion.png)

魚の模様は数字で描き、尾の列を上下にずらします。水紋は36個の点を回転・縮小して結んだ楕円です。[描画の手順](../../docs/design/gui.ja.md#描画)と[操作記録](koi.txt)を見比べてみてください。

Windows x64 のリポジトリ直下で開発版をビルドします。Chrome と Node.js 22 以降を使います。結果は表示されたフォルダに残ります。

```powershell
cargo build --locked --profile dist --bin cerune
cargo build --locked --manifest-path tools/gui/native/Cargo.toml --release
$env:CERUNE = (Resolve-Path target/dist/cerune.exe).Path
$env:CERUNE_GUI_LINKER = (Get-Command clang.exe).Source
npm ci --prefix tools/gui --ignore-scripts
node tools/gui/gallery.mjs --only=koi --animate --measure --measure-browser
```

- Native で初期画面、Play、36回の更新を待ち時間なしで再生しました。起動と終了を含む5回の中央値は通常 1,018 ms、円と線を滑らかにする `--smooth` で 1,027 ms でした。各1回の予行後に順序を入れ替えて測定し、両方とも約 1.0〜1.1 秒でした。
- 同じ実行ファイルをヘッドレス Chrome につなぎ、80 ms のタイマーで36回更新しました。画面の要素を置き換えた間隔は最短 120.0 ms、中央値 124.4 ms、最長 141.2 ms です。待ち時間に次の画面の計算・転送・表示準備が加わります。動画では72画面から1枚おきに選び、160 ms ずつ表示します。

## 静止画を作る

[print.ceru](print.ceru) に幅、高さ、縦横の標本数、絵の番号（0 は惑星、1 はジュリア集合）を渡します。次の例は各画素の中心から上下左右に1/4画素ずらした4点を計算して RGB を平均します。幅と高さは最大7680×4320、幅は高さの3倍まで、標本数は各軸1〜4です。

```powershell
cerune build native gallery/print.ceru --target x86_64-pc-windows-msvc --linker $clang -o pixels
.\cerune-print.exe .\pixels\program.exe 1920 1080 2 0 planet.png
.\cerune-print.exe .\pixels\program.exe 3840 2160 2 1 julia.png
```

![固定小数点で反復計算したジュリア集合](images/julia.png)

信頼できるプログラムと新しい保存名を指定してください。出力ツールは32行ごとに新しい一時フォルダを指定してプログラムを起動します。各回で渡す順は幅、高さ、先頭行、行数、標本数、絵の番号です。アプリは `tile.rgb` に左上から RGB 各1バイトを書きます。全行の長さを確認してから PNG を公開します。

### Armillary · 交差する環（開発版）

[![星空に浮かぶ真珠を囲み、三色の環が互いに前後を入れ替える](images/armillary.png)](print.ceru)

上の交点では緑の環が青の手前を通り、反対側では奥に回ります。各標本で環を傾ける前の半径と、見る人に向かう高さを求めます。高さが最大の面に光を当て、同じ高さなら番号の小さい環を選びます。絵の番号 2 と 3 で調べる順を逆にできます。

リポジトリのルートで開発版の [print.ceru](print.ceru) を使い、`cerune-print.exe` を PATH に加えて実行します。

```powershell
cerune build native examples/gallery/print.ceru --target x86_64-pc-windows-msvc --linker (Get-Command clang.exe).Source -o target/rings
cerune-print.exe .\target\rings\program.exe 1920 1080 2 3 target/reverse.png
cerune emit-c examples/gallery/print.ceru -o target/rings.c
clang.exe -O3 target/rings.c -o target/rings.exe
cerune-print.exe .\target\rings.exe 1920 1080 2 2 target/forward.png
Get-FileHash target/reverse.png,target/forward.png
```

Full HD の PNG は SHA-256 が一致しました。[自動試験](../../tools/gui/native/tests/print.rs)では交点の色を調べ、HIR・MIR・SSA・VM で上の7行と下の9行を描いた結果を16行まとめて描いた画像と照合します。

Windows x64、Cerune v0.9.0、Clang 22.1.8。各条件で1回、各画素を2×2点で計算し直しました。時間には32行ごとの起動と PNG 保存を含みます。メモリは書き出す側と各帯を描く側で測ったワーキングセットの最大値です。掲載画像は 960×540、3×3点です。

| 画素数 | 経路 | 秒 | PNG 出力（バイト） | 描画（バイト） |
| --- | --- | ---: | ---: | ---: |
| 1920×1080 | C | 3.290 | 5,517,312 | 6,832,128 |
| 1920×1080 | Native | 18.212 | 5,779,456 | 7,311,360 |
| 2560×1440 | C | 5.137 | 5,591,040 | 7,880,704 |
| 3840×2160 | C | 10.095 | 5,705,728 | 9,965,568 |
| 7680×4320 | C | 31.948 | 6,111,232 | 16,232,448 |

## ブラウザと再生

リポジトリのルートで Node.js と Chrome を使う例です。各作品の同名の txt は Windows での操作手順です。[再生と PNG の作り方](../gui/README.md)も参照してください。

```sh
npm ci --prefix tools/gui --ignore-scripts
node tools/gui/host.mjs --observe -- run examples/gallery/bloom.ceru
```
