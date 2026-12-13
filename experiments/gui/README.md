# 6つの用途で画面を試す

[English](README.en.md) · [描画とイベント](../../docs/design/gui.ja.md)

[実行スクリプト](run.mjs)は信頼できるローカルのチェックアウトを使います。Cerune と同じ親ディレクトリに下表の6件を置きます。Node.js 22.18 以降を使い、[ブラウザ版](../../examples/gui/README.md)の準備を済ませ、[LiseOS](https://github.com/Cerune-Lang/LiseOS) の監査済み ELF を指定してください。実行場所は Cerune のルートです。

```sh
node experiments/gui/run.mjs .. /path/to/liseos.elf
```

| ディレクトリ | 使うもの | 操作と確認 |
| --- | --- | --- |
| stelle | world.ceru | ランタンを受け取り、下へ移動して座標を確認 |
| Tarot | cards.ceru の78枚 | 魔術師の逆位置を選んで説明を確認 |
| Nerune | semantic_ir.ceru の ReLU | Studio の決定面表示を参考に、セルを選びバイアスを変えて値を確認 |
| Tint-St | origins.ts の注釈読取り | 生成した ASM からソースの範囲へ移動。棒の高さはバイト数 |
| Cisa | cpu.ceru | 一時コピーで各命令実行後の PC を記録。追加した記録を除いた出力を原版と照合 |
| LiseOS | ELF64 の PT_LOAD | メモリ上のサイズ、仮想アドレス、権限を確認 |

操作はオフラインのテスト用ページで行い、画像と作業用ソースを `target/gui-preview` に残します。LiseOS では監査済みの ELF から各領域の大きさと権限を読み取ります。カーネルの起動は LiseOS 側の試験で扱います。

[stelle 第1章の地図](https://github.com/Cerune-Lang/stelle/pull/19)はゲーム本体に入っています。移動できない方向を選び、ランタンを手に入れ、橋を復元して日記を探す操作を再生し、全19画面の描画命令を HIR・MIR・SSA・VM で照合します。
