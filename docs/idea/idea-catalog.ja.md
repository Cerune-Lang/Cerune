# Cerune 実験テーマ集

日本語 | [English](idea-catalog.en.md)

Ceruneで試すと面白そうな実験・dogfooding・アイデアのカタログです。

この文書はロードマップではありません。ここにある項目は実装予定や互換性の約束ではなく、現在または将来のCeruneで試せそうな題材を集めたものです。

2026-11-26のmasterの文書・exampleを基準に、現行の機能で試せる部分と将来の機能が必要な部分を区別します。各題材の実装・成功を確認した一覧ではありません。現在の機能・優先順位は[ロードマップ](../design/language-roadmap.ja.md)、実行条件は各設計文書を参照してください。

## CPU / ISA

- **RV32Iインタプリタ** — レジスタ・PC・メモリ・decodeを全部Ceruneで。
- **x86-64 / RISC-V 命令列比較** — 同じ小さな計算を異なるISAで手書きし、命令・レジスタ・分岐・呼出規約を観測。RISC-V向けCerune backendの実装とは区別する。
- **6502 subsetエミュレータ** — flag処理が型とbit演算の良いストレステスト。
- **CHIP-8 VM** — 小さいので最初の完成系に向く。
- **LC-3エミュレータ** — 教育用ISAなので観測思想との相性がいい。
- **独自8bit CPU** — ISAそのものを設計してCisaと比較。
- **stack machine** — JVM的なoperand stackの最小模型。
- **register machine** — stack VMとの性能・IR形状比較。
- **accumulator machine** — ISA設計の差を観測。
- **microcode simulator** — 1命令をさらに細かいmicro-opへ分解。
- **5段pipeline simulator** — IF/ID/EX/MEM/WBとhazardをシミュレーション。
- **branch predictor simulator** — always-taken、2-bit predictorなどを比較。
- **cache simulator** — direct mapped / set associative / LRU。
- **TLB simulator** — 仮想アドレス変換の模型。
- **page replacement simulator** — FIFO/LRU/Clock比較。
- **ALU simulator** — add/sub/shift/flagsを明示的に構成。
- **restoring division** — `/`を使わず除算器を作る。
- **Booth multiplier** — 乗算アルゴリズム自体を観測する。

## VM

- **Brainfuck interpreter** — 極小言語を全backendで実行。
- **Forth風VM** — stackとdictionaryを簡略化して実験。
- **WebAssembly極小subset interpreter** — i32命令だけから開始。
- **JVM風bytecode subset** — local/stack/branch/callだけ。
- **Lua風register VM** — stack VMとの比較に向く。
- **bytecode verifier** — stack heightや型整合性を静的に検査。
- **superinstruction実験** — 命令融合前後でVM性能比較。
- **threaded-code風dispatch比較** — 現行機能の範囲でdispatch方式を比較。

## Compiler / Language Processing

- **極小言語のlexer** — 入力をu8配列として埋め込めば今でも可能。
- **arithmetic expression parser** — `1 + 2 * 3`程度から。
- **Pratt parser** — precedence設計の教材に。
- **JSON subset parser** — string制約を避けてbyte配列入力でもよい。
- **S式parser** — 最小の構文木実験。
- **tiny BASIC parser** — 行番号＋式＋goto程度。
- **tiny assembly parser** — 独自VMと組み合わせる。
- **tiny language → bytecode compiler** — frontend/backendをCerune自身で再現。
- **tiny language → Cerune IR風IR** — コンパイラ内コンパイラ。
- **Cerune subset parser** — self-hostingへ向かう最初の一歩。
- **Cerune subset formatter** — parserより実用寄りのdogfooding。
- **constant folder** — ASTを畳み込み。
- **dead code elimination** — 小さいIRを対象に。
- **copy propagation** — MIR思想と直結。
- **common subexpression elimination** — value numbering実験。
- **constant propagation** — latticeをenumで表すと綺麗。
- **SCCP** — CFG＋lattice＋reachability。
- **liveness analysis** — register allocationの前段。
- **reaching definitions** — dataflow解析の教材。
- **dominator計算** — iterative algorithmで十分書ける。
- **dominance frontier** — SSA構築の前準備。
- **SSA変換器** — Cerune本体の既存SSA変換とは独立に極小CFGで作り、φ配置・検証・逆変換を比較する。
- **φ elimination** — SSA→non-SSA lowering。
- **linear-scan register allocator** — Native backendとの比較材料。
- **graph-coloring register allocator** — 小規模CFGで。
- **instruction selection** — tree pattern matchingの実験。
- **peephole optimizer** — `x + 0 → x`など。
- **superoptimizer** — 短い命令列を総当たりして等価な最短列を探す。
- **peephole rule mining** — 総当たり結果から最適化則を発見。
- **expression equivalence checker** — 小bit幅なら全入力列挙で完全比較。
- **mutation testing engine** — IRを変異させ意味差を検出。
- **reducer / delta debugger** — backend差分を起こす最小プログラム探索。
- **metamorphic testing** — 意味保存変換後に結果一致を見る。
- **random program generator** — deterministic PRNGで小プログラム生成。
- **differential compiler tester** — HIR/MIR/SSA/VM/C/LLVM/QBE/WAT/Nativeの結果を比較し、独立した期待値も用意する。経路間の一致だけでは正しさを保証しない。
- **abstract interpreter** — constant / interval domain。
- **interval analysis** — overflowやbounds解析にもつながる。
- **symbolic executor** — 小さい整数領域限定なら面白い。
- **CFG interpreter** — AST実行との比較。
- **e-graphの極小実装** — equality saturation入門。
- **IR provenance可視化用trace生成** — NodeIdがどこへ流れたかを記録。
- **backend間命令数比較** — 同じCerune programが各生成先でどう膨らむか。
- **code-size研究** — LLVM/QBE/自前Nativeで生成物サイズ比較。
- **optimization-resistant test suite** — 評価順など壊しやすい意味を集める。
- **backend bug zoo** — overflow、shift、NaN、u64の最大値付近などを1テーマ1例にする。
- **ABI playground** — SysVとWindows x64の引数配置比較。
- **calling convention visualizer用データ生成** — 引数型ごとの配置を追跡。

## Formal / Verification

- **small-step semantics interpreter** — 1ステップずつ状態遷移。
- **big-step vs small-step比較** — 同じ言語を2意味論で実装。
- **type preservation checker実験** — tiny language限定。
- **progress property探索** — stuck状態を総当たり。
- **bounded model checker** — 状態数を限定して全探索。
- **finite-state protocol model checker** — deadlockやunsafe stateを探索。
- **SAT solver** — iterative DPLL。
- **bit-vector SAT toy** — u8程度の式を総当たりでも面白い。
- **BDD** — boolean functionの共有表現。
- **tautology checker** — 命題論理の教材。
- **CNF変換器** — parserと組み合わせても良い。

## Math / Numerical Computing

- **行列積** — backend比較の定番。
- **matrix-vector product** — SIMD前段の基準kernel。
- **Gaussian elimination** — 浮動小数点挙動が見える。
- **LU decomposition** — 配列と数値演算を酷使。
- **Jacobi iteration** — 反復計算に向く。
- **Gauss-Seidel** — 更新順序の意味が出る。
- **Conjugate Gradient簡易版** — linear algebra stress test。
- **determinant** — 小サイズ固定配列なら綺麗。
- **polynomial evaluation** — Horner法比較。
- **Newton法** — sqrtや方程式解法を自前実装。
- **bisection method** — deterministicでbackend比較しやすい。
- **Monte Carlo π** — PRNGの題材にも。
- **numerical integration** — 台形則、Simpson則。
- **finite difference** — PDE実験への入口。
- **heat diffusion** — 既存方向性とも合う。
- **wave equation** — 時間発展型simulation。
- **cellular automata** — 整数だけでも豊富。
- **Conway's Game of Life** — 盤面の端のセルを更新するとき、配列外を参照しないか試せる。
- **elementary cellular automata** — Rule 30/110など。
- **Langton's Ant** — state machine＋grid。
- **Mandelbrot** — f32/f64差が見て分かる。
- **Julia set** — 同上。
- **logistic map** — floating-point divergenceが非常に面白い。
- **chaotic pendulumの簡易数値積分** — 誤差増幅の教材。
- **N-body** — O(N²) benchmark。
- **boids** — deterministic群集simulation。
- **reaction-diffusion** — 配列計算のstress test。
- **random walk** — PRNG＋統計。
- **percolation simulation** — grid＋union-find。

## DSP

- **DFT** — 複素数をstructで表す。
- **iterative FFT** — 再帰なしでも書ける。
- **FIR filter** — signal processing入門。
- **moving average** — 最小DSP。
- **convolution** — 画像にも音にもつながる。
- **fixed-point DSP** — overflow semanticsを活かせる。

## Image Processing

- **grayscale convolution** — 画像を数値配列として扱う。
- **box blur** — 最小フィルタ。
- **Gaussian blur近似** — kernel演算比較。
- **Sobel edge detector** — integer演算でもいける。
- **thresholding** — SIMD/GPU候補にもつながる。
- **ordered dithering** — 出力をASCIIでも確認可能。
- **Floyd–Steinberg dithering** — 評価順が重要。
- **ASCII renderer** — 外部I/Oなしでも成果が見える。

## Graphics

- **triangle rasterizer** — barycentric coordinatesとz-buffer。
- **wireframe renderer** — 3D変換の最小系。
- **fixed-point rasterizer** — 整数意味論が生きる。
- **software z-buffer** — array-heavy。
- **voxel renderer** — gridとray stepping。
- **tiny ray tracer** — sqrt等を自前近似しても面白い。
- **signed-distance ray marcher簡易版** — 数値近似の実験。

## Crypto / Hash

- **CRC32** — bitwise stress testとして優秀。
- **Adler-32** — 小さいchecksum。
- **FNV-1a** — hash tableにも使える。
- **MurmurHash系toy** — overflow/rotateの試験。
- **SHA-256実装** — u32 bit演算を徹底的に使う。
- **ChaCha quarter-round** — rotate/add/xorの美しいstress test。

## Encoding / Compression / ECC

- **Base64 encoder/decoder** — byte配列操作。
- **hex codec** — 最小binary codec。
- **varint codec** — 127/128や16383/16384など、符号化後のバイト数が変わる値を試す。
- **UTF-8 validator** — string indexingがなくてもbyte列なら実験可能。
- **RLE** — 最小圧縮。
- **delta encoding** — 数列向き。
- **LZ77 toy** — sliding windowの教材。
- **Huffman coding** — priority queueとtreeを配列indexで。
- **parity / Hamming code** — bit-level処理。
- **Reed–Solomon toy** — finite field演算。

## Algorithms

- **quicksort** — 再帰版と明示stack版の状態管理・呼出し深さを比較。
- **mergesort** — iterative版。
- **heapsort** — 配列で表した親子要素の大小関係と交換処理を確かめる。
- **radix sort** — 整数型が豊富なので相性良い。
- **binary search** — 空配列、先頭・末尾、見つからない場合を試す。
- **union-find** — graph/grid系の基盤。
- **BFS** — queue実装込み。
- **DFS iterative** — 再帰DFSと明示stack版の探索順・資源使用を比較。
- **Dijkstra** — priority queue込み。
- **A*** — heuristic＋state。
- **Floyd–Warshall** — 配列だけで書きやすい。
- **topological sort** — DAG処理。
- **strongly connected components iterative版** — 少し難しい良題材。
- **max-flow** — residual graph実験。
- **bipartite matching** — graph algorithm教材。
- **bloom filter** — bitset＋hash。
- **bitset library** — compiler解析にも使える。

## Data Structures / Memory

- **binary heap** — schedulerにも使える。
- **ring buffer** — VMやnetwork simulation向き。
- **hash table** — language/runtimeの基礎。
- **open addressing比較** — linear/quadratic probing。
- **trie** — indexを使ったarena表現。
- **arena allocator模型** — pointerなしでもindex arenaとして。
- **bump allocator simulator** — allocator思想の最小形。
- **buddy allocator simulator** — OS教材。
- **slab allocator simulator** — サイズクラス。
- **mark-and-sweep GC simulator** — heapをindex graphとして。
- **reference counting simulator** — cycle問題を再現。
- **copying GC simulator** — semispaceを配列で。

## OS

- **round-robin scheduler** — deterministic simulation。
- **priority scheduler** — starvationも観測可能。
- **MLFQ simulator** — scheduler比較。
- **Banker's algorithm** — deadlock avoidance。
- **deadlock detector** — wait-for graph。
- **virtual memory simulator** — page table＋fault。
- **inode/block filesystem simulator** — diskを配列としてモデル化。
- **journaling crash simulator** — crash pointを全列挙。

## Database

- **row-store engine** — array of structs。
- **column-store engine** — struct of arraysと比較。
- **selection/filter executor** — query engine最小形。
- **nested-loop join** — 最初のjoin。
- **hash join** — hash tableもdogfood。
- **sort-merge join** — sort＋merge。
- **bitmap index** — bitset活用。
- **B-tree simulator** — ファイル保存なしでキーの挿入、ノードの分割、親子参照を試す。
- **B+tree simulator** — page layout教材。
- **MVCC simulator** — transaction visibility。
- **WAL state machine** — recovery設計。
- **query planner toy** — join orderのcost比較。

## Distributed Systems

- **Lamport clock simulator** — message queueを配列で。
- **vector clock** — causal order。
- **two-phase commit** — failure stateの模型。
- **Raft state machine** — network自体をdeterministic simulation。
- **Paxos toy model** — 実装より状態探索が面白い。
- **gossip protocol simulator** — convergenceを見る。
- **CRDT G-Counter** — mergeの意味を確認。
- **PN-Counter** — 状態merge。
- **OR-Set toy** — CRDTをもう一段進める。
- **consistent hashing** — node追加時の再配置を可視化。
- **leader election simulator** — bully/ring系。
- **network partition simulator** — partition前後のstate比較。

## Protocol

- **TCP handshake state machine** — packet自体は構造体で。
- **retransmission protocol toy** — timeoutをlogical clockで。
- **stop-and-wait ARQ** — 最小信頼通信。
- **sliding-window protocol** — ring bufferと相性良い。
- **DNS packet parser toy** — byte-level parsing。
- **HTTP request parser subset** — 外部通信なしでもparserは書ける。
- **binary packet decoder** — embedded test vectorで十分。
- **packet checksum verifier** — network＋CRC。

## Games

- **Tic-tac-toe engine** — 最小game state。
- **Connect Four** — bitboardにも発展できる。
- **Othello/Reversi** — bit演算版が特に面白い。
- **Checkers engine** — move generation。
- **Chess move generator** — search抜きでも十分大作。
- **bitboard chess experiments** — u64の実践題材。
- **Sudoku solver** — iterative backtracking。
- **maze generator** — PRNG＋grid。
- **maze solver** — BFS/A*。
- **roguelike combat simulator** — enum/matchが映える。
- **Tetris rules engine** — renderingなしでも成立。
- **Snake simulation** — state更新の教材。
- **ECS toy** — entity/componentをindexベースで。
- **deterministic replay system** — 同入力→同stateを全backend比較。

## Automata / Matching

- **DFA engine** — parser/regex基盤。
- **NFA engine** — regexへ。
- **regex subset matcher** — `* + ? |`程度。
- **glob matcher** — 実用寄り。
- **Aho–Corasick toy** — multi-pattern search。
- **KMP** — string/byte matching。
- **Boyer–Moore toy** — byte配列で。

## Simulation

- **traffic light controller** — state machine最小例。
- **elevator controller** — event/stateの教材。
- **vending machine** — exhaustive matchが生きる。
- **railway signaling toy** — safety invariant付き。
- **packet router** — queue＋routing。
- **load balancer** — round robin/least-load。
- **job scheduler** — queueing theory風。
- **warehouse robot grid** — pathfinding＋state。
- **predator-prey grid** — deterministic cellular model。

## Testing

- **xorshift PRNG** — 他のランダム試験の土台。
- **PCG系PRNG** — unsigned arithmeticの題材。
- **property-based test toy** — 値生成→property検査。
- **exhaustive small-domain tester** — u8なら全入力が現実的。
- **fault injection framework** — N回目の操作を失敗させる模型。
- **crash consistency explorer** — DB/FSと相性が良い。
- **state-machine fuzzing** — protocolやVMをランダム遷移。
- **backend一致signature suite** — 各経路の出力hashだけ比較。

## Cerune自身を題材にする

- **MIR stress corpus** — branch/loop/ownershipを意図的に極端化。
- **source provenance torture test** — 1式を大量loweringさせてNodeId追跡。
- **checked arithmetic torture test** — 各整数型の最小値・最大値と、その前後の演算を試す。
- **numeric conversion matrix** — 数値型の各組合せで、変換先の最小値・最大値や変換不能な値を試す。
- **f32/f64 divergence gallery** — 同じ式の差を集める。
- **negative zero / NaN gallery** — backend差が出やすい値を収集。
- **short-circuit semantics suite** — RHSがtrapする式を大量生成。
- **aggregate-copy independence suite** — array/structのコピー意味を検証。
- **module graph stress test** — import/pub/cycle診断。
- **compiler pipeline benchmark corpus** — frontend/MIR/backend別に重い例を作る。
- **「同じ意味を何通りで表せるか」展** — source/HIR/MIR/bytecode/C/LLVM/QBE/WAT/ASMを並べる。
- **semantic checksum** — 各段階から意味的fingerprintを計算して比較。
- **optimization witness** — 最適化前後で対応するNodeIdを記録。
- **source→machine provenance explorer** — 最終命令がどのsource expression由来か辿る。
- **self-hosting countdown** — lexer→parser→typechecker→IR emitterを順番にCerune化。

- **trace-v1の経路横断比較** — Call/Branch/Return/Stopの順序・NodeId・ソース位置を4実行器と生成C/LLVM/QBE/WAT/Nativeで照合する。独立した期待traceも用意する。
- **観測予算の不干渉実験** — traceの件数・バイト上限を変え、出力・停止・外部操作回数が変わらないか比較する。記録の欠落とプログラムの失敗を区別する。
- **traceからのソース分岐coverage** — 実際に選んだifの真偽を集計する。loop継続・短絡用jump・内部検査は現行Branchの対象外であり、一般のCFG coverageとは区別する。
- **SSA往復の出自監査** — 元MIR・SSA・変換後MIRの対応表を読み、合流・並列copy・未到達blockを比較する。構造の一致を意味保存の証明としない。
- **LIRから機械語への出自探索** — 同じtargetのLIR・注釈ASM・個別emitしたObjectの位置を、SASHIMIの出自情報や逆アセンブル結果と照合する。0バイトの要素・合成命令・再配置も区別する。

実行トレースと保存形式は[可観測性の契約](../design/observability.ja.md)・[観測bundle](../design/observation-bundle.ja.md)・[LIRの観測](../design/lir-observation.ja.md)を参照する。NodeIdは一回のコンパイル内の識別子であり、編集後・別版の同じ番号を同一ノードと仮定しない。

## AI × Compiler

- **AI生成programのdifferential検証** — AIにCeruneを書く側を任せ、経路間の一致と独立した期待値で検査する。共通の誤りを見逃す可能性も調べる。
- **AI生成optimization ruleの検証** — AIが出したrewriteを小bitwidthで全数検証。
- **AIにbug-inducing programを探索させる** — compiler fuzzingと相性がいい。
- **AIによるIR説明と実際のtraceの比較** — 「AIはこのloweringを正しく説明できるか」。
- **自然言語→Cerune→多backend比較** — AI codingの正しさをcompiler側で挟む。
- **同じ仕様から複数実装をAI生成して相互比較** — N-version programmingっぽい実験。
- **AI生成compiler passのmutation testing** — “それっぽく動く”最適化を壊して検出力を見る。

- **固定重みの小型ニューラルネット推論** — 行列積・活性化・出力計算をCeruneで記述し、f32/f64・経路間の数値差を観測。学習機能の実装とは区別する。
- **Transformer演算の極小模型** — 固定サイズの行列・attentionの一部を独立した計算題材にし、必要な演算や近似の制約を明示して比較。LLM全体の実行は前提にしない。

## Research

- **HIR/MIR semantic distance測定** — lowering前後の命令数・基本ブロック数・分岐数を数えて比較する。これは構造差の指標であり、それだけで意味差を測るものではない。
- **backend semantic drift分類** — どの種類の意味差がどこで発生するか。
- **provenance保持コスト測定** — NodeId/span追跡がコード量・速度に与える影響。
- **observability vs optimization tradeoff** — 観測可能性を残すとどこまで最適化できるか。
- **checked semanticsのコード生成コスト** — overflow/bounds checkのbackend別コスト。
- **IR granularity比較** — 粗いHIRと細かいMIRで解析容易性がどう変わるか。
- **SSA化前後の可読性・観測性比較** — Ceruneのテーマど真ん中。
- **VM vs MIR executor vs Nativeのバグ局在性** — エラーがどの層で見つけやすいか。
- **differential testing oracle independence** — 共通loweringを共有するとoracle独立性がどこまで落ちるか。
- **deterministic compiler artifacts** — 同じ入力→完全同一出力をどこまで保証できるか。
- **reproducible build toy** — source/hash/targetから成果物同一性を検証。
- **「最適化しても説明できるコンパイラ」** — optimization provenanceを第一級の出力にする。

- **有限意味モデルの変異検証** — [Leanの有限例](../design/lean-verification.ja.md)を基点に、分岐先・停止出自・fuelを意図的に変え、どの誤りを対応定理が拒否するか調べる。全言語の証明とは区別する。
- **観測traceの比較コスト** — 同じ入力・target・toolchainでtraceなし／あり／上限到達を計測し、実行時間・記録量・診断の情報量を比較する。
- **共通runtimeと独立オラクルの検出力** — 共有された演算・I/O処理とbackend固有処理に別々の変異を加える小さな試験用実装を用意し、経路間比較と独立期待値がそれぞれ検出する差を調べる。

### 将来の研究構想（未実装の機能を含む）

- **出自を用いたObject最適化の探索予算比較** — [#325](https://github.com/Cerune-Lang/Cerune/issues/325)を基に、小さな候補集合で固定順・貪欲・ランダム・UCB1を同一評価予算で比較する。まず外部の模型でもよい。実Objectの書換え・意味／ABI／再配置の検証器は別途必要。
- **多世代生成経路の選択模型** — [#235](https://github.com/Cerune-Lang/Cerune/issues/235)・[#249](https://github.com/Cerune-Lang/Cerune/issues/249)を基に、有限の生成履歴を模擬し、全探索・pairwise・失敗履歴優先の検出力と費用を比較する。現行の多経路セルフホストを前提にしない。
- **小規模MLPの編集可能な意味IR** — [Nerune #1](https://github.com/Cerune-Lang/Nerune/issues/1)の仮説を、まずPython等の既存環境で検証する。編集で変化するはずの入力と変化しないはずの入力を事前に分け、重みへの反映後に両方を検査する。汎用の重み意味論やCeruneでの学習機能を前提にしない。

## 配布された成果物を題材にする

Ceruneで書いた計算内容の比較だけでなく、**完成した実行ファイルや将来のIR/VM Imageを、ビルドしたディレクトリから別の場所へ移し、検証して起動できるか**を試す。生成直後の実行結果を比べるテストとは異なり、配布先で必要なファイル・runtime・互換性も調べる。

[実行経路とbuild / release](../design/owned-routes.ja.md)ではNative build / release初版が実装済み。IR/VMのImage形式・検証器・loader・build / releaseは未実装。以下は実験案であり、互換性・安全性・実装時期の約束ではない。

### 現行Native releaseで試す

- **release持ち出しテスト** — 配布ディレクトリをbuild環境から切り離し、manifestに記録されたtarget・system runtimeの条件下で起動できるか確認。
- **配布証跡checker** — 配布された実行ファイルのSHA-256、直接runtime要件、build出自とmanifestの整合性を監査。

- **Native配布のruntime要求行列** — 子プロセスあり／なし、Windows/Linux target、本文あり／なしのreleaseを比較し、直接runtime要求・リンク入力・ハッシュを確認する。配布先での動作は別に検証する。
- **配布物の欠落・改変検出** — 実験用コピーの規定ファイルを欠落・変更させ、manifestとの不一致を検出する。ハッシュ照合を署名・真正性の保証と混同しない。

### IR/VM Imageとloaderができたら

- **Image round-trip** — IR/VMをImageに保存→別プロセスで検証・load→実行し、保存前の実行と比較。
- **compiler不要の小型配布物** — Image＋互換runtimeだけを渡し、compiler抜きで動く最小配布構成と依存条件を測る。
- **Image互換性試験場** — 形式版・意味版・runtime版を交差させ、受理・拒否・診断を表にする。
- **不正なImageをロード前に拒否する検証** — 型・参照・所有情報・資源上限に不正値を入れた保存物を作り、実行を始める前に拒否できるか確認する。形式検証はsandboxの代わりではない。
- **配布後の停止位置逆引き** — 配布Imageで生じた停止・診断を、保存された出自情報から元のsource位置とbuild記録へ戻す。

### 埋め込みAPI・ホスト連携が追加されたら

- **差し替え可能なVMロジック** — ゲームやsimulationの計算部分をImageで配り、host側でload・呼出し・差し替え。型付きhost API、version互換、資源制限も実験対象。

## ブラウザ・GUIからの実行と子プロセス管理を試す

現在のWATから生成した関数をJavaScript/TypeScriptで呼ぶ機能、Native実行ファイル、Windows/Linuxで子プロセスを起動・監視する共通runtimeを使った実験案。4実行器と生成C・LLVM・QBE・Native・WAT参照hostの子プロセス接続は実装・比較済み。Windows/Linuxの明示登録、targetに合うruntime archive・Linux監督や参照hostなど、経路別の実行条件が必要であり、ブラウザ内で任意のOS子プロセスを起動できるという意味ではない。現状は[子プロセスのロードマップ](../design/language-roadmap.ja.md)と[生成経路からの子プロセス呼出し設計](../design/subprocess-generated.ja.md)を参照する。

- **ブラウザWasmとGUI起動のNative実行ファイルを比較** — 同じCeruneプログラムをブラウザ内のWasmとGUIから起動した実行ファイルで動かし、出力・終了状態・失敗時の表示と回収方法を比較する。
- **子プロセスの起動から終了後の回収まで記録** — 起動、標準入出力、終了コード、タイムアウト、取消し、残ったプロセス・入出力の回収を時系列で記録し、WindowsとLinuxで違う箇所を確認する。
- **子プロセス呼出しを全対応経路で比較** — 同じ登録済みの子をHIR/MIR/SSA/VM・生成C/LLVM/QBE/Native・WAT参照hostから呼び、終了コード・失敗・部分出力を比較する。
- **ブラウザ・GUI・CLIと実行プログラムの要求・応答形式** — 実行する処理・引数・結果・エラーを渡す小さなメッセージ形式を定義し、順序違い、不正な値、途中切断を再現する。ネットワークI/Oは不要。

- **登録済みツールのバッチ実行器** — 有限個の引数・入力を登録済みの子へ送り、各Outcomeと部分出力を保存する。shell・任意コマンド実行・並行起動は不要。
- **子プロセス失敗からの継続比較** — 未接続・非0終了・期限超過・出力上限を区別し、呼出し元の後続処理と結果を比較する。実OSの時間差は別に扱う。
- **起動前の予約境界テスト** — heap・stdout/stderr予算を変え、予約失敗時に子が起動しないことを検証用の子や試験接続で確認する。
- **外部副作用の比較用fixture** — 経路ごとに独立した作業ディレクトリと登録済みの決定的な子を用意し、外部操作の回数・出力・停止を比較する。一般のrecord/replayは未実装（[#104](https://github.com/Cerune-Lang/Cerune/issues/104)）。

### 型付きホスト関数の実験

[VM 埋め込み](../design/vm-embedding.ja.md)の Rust API と [WAT ライブラリの JS/TS API](../design/wat-js-bindings.ja.md) で同じ関数を試せます。WAT の公開引数と結果には `i32`・`f64`、開発版では `f32` も使えます。開発版の `emit-wat-library` で生成した WAT を外部で Wasm に変換し、同時に生成した JS から呼びます。

- **反復呼出しベンチマーク** — 共通のf64計算関数についてVM埋め込みと生成Wasmを比較し、準備・compile/instantiate・反復実行の費用を分ける。
- **型付き境界の拒否行列** — 生成JSに範囲外i32、余分な引数、暗黙変換を要する値、NaN・負のゼロ等を渡し、拒否と正常な特殊値を区別する。
- **停止後のホスト再利用比較** — WAT wrapperの引数検査失敗と実行時停止を区別し、ハンドルの再利用・再生成を検査する。VMの呼出しごとの状態とは別契約として比較する。

## I/Oを使う題材（現行機能と将来の拡張）

`std:io`の行入力、`std:fs`の限定的な読取り・新規保存、引数取得は実装済み。一方で任意のバイナリI/O、豊富な文字列操作、ネットワークI/Oなどは未対応である。以下は現在の機能で試せる部分実験と、追加機能が必要な題材を併記している。

- **grep風ツール** — byte/string処理の実用品。
- **wc/cat/head風CLI** — まず文字列の読取り・行入力で可能な最小版を作り、バイト単位の処理は機能追加後に比較。
- **CSV processor** — parser＋集計。
- **JSON pretty-printer** — parser/formatter dogfooding。
- **binary inspector** — byte processingの本命。
- **assembler/disassembler CLI** — Cisa/Ceruneとの相性抜群。
- **compiler artifact explorer** — `.ceir/.mir/.ll/.ssa/.s`を横並びに。
- **tiny database CLI** — in-memory engineから自然に伸ばせる。
- **image filter CLI** — PPM/PGMから始めると実装が軽い。
- **network packet analyzer** — byte parsing＋protocol state。
- **REPL** — 言語処理系として一気に“使ってる感”が出る。
- **CeruneでCerune compiler frontend** — self-hostingの本格化。

- **テキストfixtureの新規保存・再読込み** — 独立した作業ディレクトリで入力・結果を保存し、空・日本語・改行・上限ちょうどを比較する。上書きや追記を前提にしない。
- **ファイルI/Oの失敗ギャラリー** — 不正な名前・上限超過・既存ファイルへの新規保存を小さな例で試し、停止理由・出自・先行出力を比較する。試験用ディレクトリだけを使う。
- **行入力とflushの対話実験** — 質問をflushしてからホストが固定応答を送り、出力順・EOF・上限超過を比較する。対応するstdin/hostを明示し、一般の対話端末対応とは区別する。

## 配列の並列計算

- **matrix kernel CPU/GPU比較** — 同じ入力と要素型で行列の積を照合する。
- **heat diffusion CPU/GPU比較** — 誤差・同期・境界検査まで観測。
- **element-wise checked arithmetic** — GPUでtrap情報をどう回収するかという珍しい研究題材。

[並列計算の作例](../design/compute.ja.md)では各列から同じ位置の値を読み、整数の変換と加算、分岐、f32 の熱拡散を CPU と GPU で照合します。以下は最初の実験で検討した選択肢と検査項目です。

### 型と実行契約を先に決める

LLVMのGPU出力先を選ぶだけでは、現在のプログラムはそのまま動きません。NVPTXではホストから起動するkernelとdevice関数を区別し、GPU固有のアドレス空間を扱います。CPUの出力補助関数もそのまま前提にできません。[LLVM NVPTX guide](https://llvm.org/docs/NVPTXUsage.html)

候補の比較は次の通りです。採用するAPIや機器は未決定です。

| 候補 | 判断に必要な点 |
| --- | --- |
| WebGPU / WGSL | まず32ビット数値の限定実験を考えやすい。ただしWGSLの実行時scalar型には`u64`・`f64`がない。現在のCerune全型に対応する経路とは扱えない |
| Vulkan / SPIR-V | `shaderInt64`・`shaderFloat64`などの機能を機器に問い合わせて選ぶ。64ビット対応を全機器へ仮定しない |
| LLVM NVPTX / CUDA | NVIDIA向けの候補。kernelの呼出規約、メモリ、ホスト側の起動・回収処理を別に設計する |

型の制約は[WGSLのscalar型](https://www.w3.org/TR/WGSL/#scalar-types)、機器の機能確認は[Vulkanのfeatures](https://docs.vulkan.org/spec/latest/chapters/features.html)を根拠にしています。未対応の`u64`を`f32`などへ黙って変換してはいけません。対応範囲を明示して診断するか、同じ意味を保つ代替実装を別途検証します。

GPU対応では少なくとも次を観測可能にします。

- 入出力の要素型・長さ・配置、ホストとdeviceの所有境界、転送と結果回収。
- 要素番号と処理の対応、起動する仕事の範囲、同期の位置。実行中の外部書き換えを観測APIとして公開しない。
- 整数の範囲検査と添字検査。失敗時は理由・ソース位置・論理的な要素番号を回収する契約を定める。
- 浮動小数点の丸め、演算のまとめ方、比較基準。許容誤差で比較する場合は先に明示し、既存CPU経路の意味を黙って緩めない。
- コンパイル・転送・kernel実行・回収の時間を分けた記録。小さい例で速くなるとは仮定しない。

GPU内の実行順全体をCPUの`print`順と同一視しません。最初はkernel内の出力を禁止し、回収後にホストが要素順に表示する境界を明示します。同期の必要性は[Vulkan compute tutorial](https://docs.vulkan.org/tutorial/latest/11_Compute_Shader.html)も参照してください。

### 最初の実験と完了条件

1. 読み取り専用の入力配列と、各要素が別々の場所へ書く出力配列を使う要素ごとの加算・変換を選ぶ。最初は範囲と添字の安全性を確認できる限定形にする。
2. 明示した型・機器・ツールで生成し、CPUの既知の答えと結果を比較する。未対応型や範囲不明の計算は明示的に拒否する。
3. 一般の計算へ広げる前に、失敗情報の回収を実装する。複数要素の失敗は、例えば最小の論理要素番号を採用するなど、実行順に依存しない規則を設計する。
4. 要素数が仕事のまとまりで割り切れない場合、境界外、桁あふれ、対応機能不足、転送失敗も区別して検証する。
5. その後、行列計算や熱拡散へ広げる。[matrix_vector_product](../../examples/matrix_vector_product.ceru)と[heat_diffusion](../../examples/heat_diffusion.ceru)は現在のCPU比較例であり、GPU対応済みの例ではない。[f32 の熱拡散](../../examples/compute/cells.ceru)は内側3点の1ステップを GPU でも計算できる。

最初の実験では共有領域への競合書き込み、atomic、総和の並列集約、描画、自前GPU機械語エンコーダは扱いません。

## 将来: FPGA

- **Cerune IR→簡易回路** — 算術kernelをhardware化。
- **ALU生成** — 型付き演算から回路生成。
- **finite-state machine synthesis** — enum/matchからFSMへ。

## 特にCeruneらしい候補

Ceruneの現在の特徴を最も活かしやすい候補を抜き出すと、次あたりが特に面白い。

- **RV32I / 独自CPU**
- **x86-64 / RISC-V 命令列比較**
- **tiny language + 複数executor**
- **SSA / 最適化passの観測**
- **differential compiler testing**
- **delta debugging**
- **AI生成最適化則の全数検証**
- **source→machine provenance**
- **checked arithmeticのbackend別コスト**
- **f32/f64 divergence gallery**
- **bounded model checking**
- **distributed protocol simulation**
- **self-hosting countdown**
- **Wasmブラウザ / Native GUIのホスト比較**
- **子プロセスのライフサイクル・経路差分観測**
- **固定重みニューラルネットの複数経路比較**

普通の言語では「作れる」で終わる題材も、Ceruneでは同じプログラムが

`source → HIR → { HIR実行, bytecode → VM, MIR → { MIR実行, SSA → SSA実行／MIRへ戻す, LIR → Native }, C / LLVM / QBE / WAT }`

へどう変換され、それでも意味が一致するかを観測できること自体が実験テーマになる。
