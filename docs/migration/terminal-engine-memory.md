# 端末エンジンの早期メモリ比較

現在のRust probeは単一native幅です。`cargo run --release --locked -p sodashitsu-terminal --example engine_memory -- 1 empty`のようにpanes/stateだけを渡し、readyはschemaVersion2/widthSource:unicode-width、profileなしです。history/richも同じ2引数です。旧幅指定argvやschema1 readyの受理fallbackはありません。

Node参考測定のterminal_engine_memory.pyだけが比較先Nodeのprofile6/11を選び、Rustの挙動へ渡しません。reference readyもversion2へ直接更新済みなので、生成し直した参考childを使います。compare_cells.pyは両方ともcurrent native2引数/schema2のRust artifactを要求し、profiles:[native]はtrial分類だけです。過去の幅指定binaryを現在toolへ渡さないでください。

現在のkernelはnative parser/state/reflow/typed queryへ直接切替済みです。旧xtermの挙動一致は受入条件にしません。以下は歴史的測定記録と当時の判断で、互換性維持や旧oracle実行を指示する現行手順ではありません。

以下の表と数値は幅整理前の実行記録です。新native幅で測り直した製品値ではなく、今回も正式性能を判定していません。再測定時は独立した新しい結果ファイルへ保存します。


初期比較では、32端末で履歴5000行ずつを保持するRust有限Sessionが旧Nodeエンジンより約24〜26%大きかった。その後16byte Cellへ切り替え、旧Rust約525MiBから新Rust約361MiBへ約31%削減した。以下に初期結果を残し、後半に改善後の反復比較を記録する。正式製品性能は未判定。

## 条件と対象

20261114-terminal-engine-memory、frozen HEAD176b20258b2082fa92b70abebc07e08e3023caefのXtermMirrorと、Rust release exampleを隔離したLinux/WSL2上の比較。AMD Ryzen AI 9 HX 370、Node v26.13.1、Rust1.100.0。各processはエンジンだけを1/9/32個持つ。132列×43行、scrollback5000。履歴条件は120個のASCII x+CRLFを6000行、732000byteを**各端末へ一度のwrite**で入れ、履歴5000行とcursor/先頭内容を実観測した。空条件は入力0。書込みの分割方法でも内部buffer容量が変わり得るため、普段のPTY配信へ一般化しない。

各条件3独立process、各試行で新旧順を反転。準備後0.2秒待ち、0.1秒間隔で5sampleを採り、試行内median→3試行medianを集計した。Nodeはnaturalと明示GC2回後を別phaseに記録。GC後が小さくなるとは限らず、主比較は事前仕様どおりGC後を使い、naturalも隠さない。合計72trial、108phase、540sample、失敗0、全子process正常終了。

測定器とTypeScript/AST抽出processは対象外。測定対象Nodeはplain JSとheadless/serialize（profile11だけUnicode11 addon）を読み込む。Rustは有限journalを含み、履歴を入れた端末ごとに732000byteの入力を所有する。profile11はMirrorへUnicode11Addonを適用した文字幅proxyで、TUI製品processではない。通常bufferのASCII履歴だけを測定し、画像/多数のhyperlink/結合文字等の資源は未測定。

## 実測PSS（MiB）

| 幅profile | 端末 | 状態 | Node natural | Node GC後 | Rust | Rust / Node GC後 |
|---|---:|---|---:|---:|---:|---:|
| 6 | 1 | empty | 25.08 | 25.08 | 1.23 | 0.049 |
| 6 | 1 | history | 42.48 | 42.56 | 18.03 | 0.424 |
| 6 | 9 | empty | 29.93 | 29.98 | 3.47 | 0.116 |
| 6 | 9 | history | 144.71 | 144.86 | 148.77 | 1.027 |
| 6 | 32 | empty | 38.16 | 39.30 | 9.64 | 0.245 |
| 6 | 32 | history | 415.43 | 416.69 | 524.83 | 1.260 |
| 11 | 1 | empty | 25.23 | 25.17 | 1.19 | 0.047 |
| 11 | 1 | history | 42.79 | 43.26 | 17.98 | 0.416 |
| 11 | 9 | empty | 30.21 | 30.34 | 3.33 | 0.110 |
| 11 | 9 | history | 153.04 | 153.14 | 148.86 | 0.972 |
| 11 | 32 | empty | 38.74 | 40.15 | 9.60 | 0.239 |
| 11 | 32 | history | 417.30 | 424.38 | 524.79 | 1.237 |

PSSは当該1processの比例配分メモリ。OS全体の解放可能RAMや製品全体の消費量ではない。RSS、反復間min/max、PID/startTimeと全sampleもrawへ保持した。

## 判断と次の作業

起動基礎コストはRustが小さいが、履歴を持つ端末数が増えると優位が失われる。profile6の空32端末から履歴32端末へのmedian差は、Node GC後が約377MiB、Rustが約515MiB。これは別process試行の差を参考として比較したもので、allocator/heap/cell/journalへの厳密な帰属ではない。Rustの有限journal入力の論理総量は32個で約22.34MiBだが、これをPSSから機械的に差し引かない。

次workで共通cellの保持表現と稀な属性の共有を調査し、互換機能を維持して省メモリ化する。同条件の実測と既存133case×2幅/50path、default parser/kernel、checkpoint/予算の比較を通してからlive/ANSI/PTYへ進む。Cell/Rowのsizeofだけで効果を判断しない。

親の正式目標（server+TUI PSS≤0.70B等）は**未判定**。本結果にはserver/TUI renderer、実PTY、Node拡張、Python、desktop/WebViewを含まない。正式の60秒warmup/180秒×3、CPU負荷/応答遅延/30分安定性/Windows/macOSも未実施。親T3/T12は未完了のまま。

## 証跡と再実行

[全raw/統計](../../.aidev/works/20261114-terminal-engine-memory/full-memory.json)、[環境](../../.aidev/works/20261114-terminal-engine-memory/measurement-environment.json)、[原典manifest](../../.aidev/works/20261114-terminal-engine-memory/reference-manifest.json)、[候補build証跡](../../.aidev/works/20261114-terminal-engine-memory/candidate-build-provenance.json)。測定JSONのcheckoutHeadAtMeasurementは測定時の作業tree HEADで、binaryの生成元ではない。候補exampleはc614989のsource bytesと同じものをrootがbuildし、artifact SHAも一致確認済み。

```sh
cargo build --release -p sodashitsu-terminal --example engine_memory
node tools/perf/reference_engine.mjs <frozen-repo> /tmp/reference-engine.mjs /tmp/reference-engine.json
python3 tools/perf/terminal_engine_memory.py --reference-child /tmp/reference-engine.mjs --reference-manifest /tmp/reference-engine.json --candidate target/release/examples/engine_memory --out /tmp/engine-memory-run.json
```

生成先・結果fileが既存の場合は上書きしない。短い起動確認は最後のコマンドへ`--smoke`を付ける。新しい実行先を指定し、失敗した結果も残す。元repo/稼働pane/stateへの書込み・切替はしない。

追加の[依存物監査](../../.aidev/works/20261114-terminal-engine-memory/dependency-provenance.json)でheadless6.0.0/serialize0.14.0/Unicode11Addon0.9.0の解決先・entry SHAを補完した。これは本測定後の監査で、生成childは測定時と全byte同一。新しい測定では3packageのhashも起動前に検証する。全測定rawは変更せず補足証跡を分離した。

最終reviewの追加修正で、新しい生成childはpackage名で再解決せず記録したentryを直接loadする。[新manifest](../../.aidev/works/20261114-terminal-engine-memory/review-fix-reference-manifest.json)は同じ3package/宣言を使い、loader行だけ変更した別child hashを記録する。本表の72trial rawと旧child記録は保持し、新toolの回帰・実起動を別に検証した。


## 16byte Cell適用後の反復比較

20261114-terminal-compact-cells、candidate commit975083d。元Cell24→16byte、native Colorと下位31flagsをinline、追加属性を必要時だけArcで共有し、論理bit31をprivate tagから分離した。pointer整数化なし、Cellの意味は維持。元serde330case/全133×2/50path、kernel142、workspace242、Miri strict/ASANを検証済み。

以下は同じexample sourceをCell変更前後のlibraryでbuildした旧新Rustを、条件ごと3反復・順反転・同時1子processで比較した値。132×43、5000履歴、6000行の1write、PSSは5sample median→3試行median。historyは732000byte ASCII、richは480000byte（RGB/固定IDのOSC8 link/e+0301/漢字）。rich末尾には印字spaceを置かず、先頭行を実観測している。有限journalも含む。

| 幅 | 端末 | 条件 | 旧Rust PSS MiB | 新Rust PSS MiB | PSS比 | 旧Ready CPU秒 | 新Ready CPU秒 |
|---|---:|---|---:|---:|---:|---:|---:|
| 6 | 9 | history | 148.79 | 102.76 | 0.691 | 0.09 | 0.07 |
| 6 | 9 | rich | 159.59 | 114.89 | 0.720 | 0.06 | 0.04 |
| 6 | 32 | history | 524.83 | 360.88 | 0.688 | 0.42 | 0.29 |
| 6 | 32 | rich | 563.71 | 404.77 | 0.718 | 0.24 | 0.16 |
| 11 | 9 | history | 148.78 | 102.68 | 0.690 | 0.10 | 0.08 |
| 11 | 9 | rich | 159.56 | 114.93 | 0.720 | 0.06 | 0.04 |
| 11 | 32 | history | 524.87 | 360.98 | 0.688 | 0.39 | 0.31 |
| 11 | 32 | rich | 563.70 | 404.72 | 0.718 | 0.25 | 0.16 |

Ready CPUはprocess起動＋Cell生成/parse完了までの累計tickを秒へ換算した診断値（100Hz、10ms単位）。idle CPU・継続load・正式CPU予算の代わりではない。wall timeもrawへ保存し、CPU値が小さい条件の比を一般化しない。

同じNode package3個を記録entryから直接loadして再測定した32端末の結果も示す。Node natural/GC後を分離し、古い初期値を新しい計測値へ置き換えてはいない。

| 幅 | 条件 | Node natural MiB | Node GC後 MiB | 新Rust MiB | Rust / Node GC後 |
|---|---|---:|---:|---:|---:|
| 6 | empty | 38.38 | 39.62 | 6.88 | 0.174 |
| 6 | history | 406.77 | 406.97 | 360.96 | 0.887 |
| 6 | rich | 919.92 | 923.67 | 404.77 | 0.438 |
| 11 | empty | 38.52 | 40.05 | 6.94 | 0.173 |
| 11 | history | 408.98 | 416.32 | 360.90 | 0.867 |
| 11 | rich | 920.95 | 924.43 | 404.81 | 0.438 |

内部改善目標「32履歴端末のPSS≤旧Rust0.70」は幅6/11とも約0.688で達成し、旧Nodeを超える退行も解消した。rich条件でも旧Rustより約28%減った。Nodeのrich条件はこの固定入力に対する観測で、原因のメモリprofileや実アプリ全体の削減率へ一般化しない。

全48paired trial＋108Node/new trial、210phase/1050sampleで失敗0、全子process正常終了。RSS/min/max/Ready wall/PID/startTime/CPUticksも保存した。正式server+TUI≤0.70B、製品全体・全OS・継続live・実PTY・長時間安定性の判定は引き続き未実施。

[paired raw](../../.aidev/works/20261114-terminal-compact-cells/paired-memory.json)、[Node/new raw](../../.aidev/works/20261114-terminal-compact-cells/node-memory.json)、[監査](../../.aidev/works/20261114-terminal-compact-cells/performance-audit.json)、[環境](../../.aidev/works/20261114-terminal-compact-cells/performance-environment.json)、[旧build](../../.aidev/works/20261114-terminal-compact-cells/baseline-build-provenance.json)、[新build](../../.aidev/works/20261114-terminal-compact-cells/candidate-build-provenance.json)。

```sh
python3 tools/perf/compare_cells.py --baseline <retained-old-rich-capable-engine> --candidate target/release/examples/engine_memory --out /tmp/paired-new-run.json
python3 tools/perf/terminal_engine_memory.py --reference-child <prepared-pinned-child.mjs> --reference-manifest <prepared-manifest.json> --candidate target/release/examples/engine_memory --out /tmp/node-new-run.json --rich
```

準備/短い起動確認には`--smoke`を付け、既存outputを再利用しない。例のbaselineはrich対応をCell変更前にbuildしたもので、旧初期測定のrich未対応binaryと取り違えない。
