# 端末エンジンの早期メモリ比較

32端末で履歴を5000行ずつ保持すると、現状のRust有限Sessionは旧NodeエンジンよりPSSが約24〜26%大きかった。空状態や1端末ではRustが小さい。多数の端末を前提とした保持表現の最適化を、live/ANSI/PTYへの展開前に行う。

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
