# 仕様: 隔離エンジンPSS比較

## 概要 / 設計方針
予備研究F4の32端末増加を反復して確かめる。製品コードの内部表現は変えず、終了するrelease exampleと測定toolを追加する。source/compiler抽出親processを終了した後、エンジンだけを持つ子を1つずつ測定する。

## 比較対象 / データ構造
- reference: frozen HEAD176b20258b2082fa92b70abebc07e08e3023caefのXtermMirror宣言と依存helper/theme/pixel宣言を元本文のままAST抽出。既存query fixture採取と同じ宣言集合。tools/perf/reference_engine.mjsが生成し、 source/bundle/map/全3package entry/宣言/生成artifactのSHA256をmanifestへ書く。出力は参照repo外、固定tools/compat/terminal/query-metadata-sources.jsonとhead/clean/hashを検証してから読み取る。
- childはplainJSとheadless/serializeだけ（width11時はunicode11 addon追加）を読み込む。TypeScript/AST/元server入口を測定processへ読み込まない。profile Mirror6とReplica11を用意するが、11はMirrorへaddonを適用した文字幅proxyでありTUI製品比較ではない。
- candidate: crates/terminal/examples/engine_memory.rsをcargo build --release -p sodashitsu-terminal --example engine_memoryで作る。現在Session::new/configとread-only viewだけ。finite journal/response/context等も実PSSへ含め、引算した値を実測とは呼ばない。
- 全子processの引数はpanes=1/9/32、profile=6/11、state=empty/historyのみ。132×43/scrollback5000固定。historyは120ASCII x+CRLFを6000行=732000byte、emptyは入力空。正常/代替screenの状態と履歴数、normal first/last rowの内容等をREADY JSONで返し、全Sessionの一致を検証する。history行数5000/empty0を必須とする。

## 子process protocol / 所有と終了
stdin/stdoutはNDJSONに限定せず1行JSONのREADYと短い制御command。child起動→全session準備・flush→READY（schema/implementation/panes/profile/state/dimensions/history配列/acceptedInputBytes/firstLine/cursor）。親は最大45秒でreadiness timeout、EOF/不正JSON/観測違いを失敗として保存。READY以降はstdinを待ち、Nodeのgc commandで2回global.gc→ACK、exitでdispose/dropして正常終了。RustはGC command無し。親は既存collectorで明示PID/startTimeを追跡し、finally作ったchildだけに終了指示、timeout時terminate→killする。livePIDの自動探索はしない。

## 計測 / 結果
tools/perf/terminal_engine_memory.pyは1/9/32×empty/history×6/11×reference/candidateを各3反復、反復ごとに新旧の順を反転。各childは準備後warmup0.2秒/5sample×0.1秒（既存sample_linux.collect）でnatural PSS/RSS/CPUを観測。NodeだけGC2回後も同じ条件で追加観測。GC前/後は混ぜず、candidate natural対reference postGCを保持量寄りの保守的比較として主表へ、reference naturalも別表へ出す。全体formalのwarmup60/180秒は未実施であると固定表記する。

record schemaVersion1/kind=preliminary-terminal-engine-memory、設定・inputSHA・元HEAD/候補build証跡と測定時checkoutHeadAtMeasurement・artifactSHA・OS/runtime・MemAvailable/cgroup・raw collector fragments・readiness・exit・failureを保持する。sample不足/collector.failure/child非zeroをpassにしない。途中でも各trialを保存し、再実行先の既存outputは上書き拒否。medianは各trial sample medianから3反復medianを作り、空/満historyごとに絶対PSS/RSSと差・比を示す。engineの傾向以外の削減率を示さない。共有baselineを差し引いた参考傾向は明確に推論と記す。

## API / 実行
reference_engine.mjs <frozen-repo> <output-child.mjs> <manifest.json>（生成先は双方参照repo外/別path、既存出力拒否）。terminal_engine_memory.py --reference-child PATH --reference-manifest PATH --candidate PATH --out PATH、内部mainの設定は固定し、--smokeだけ1端末/両profile/両state/1反復/短いsampleへ縮小する。smokeも正式値と混同しない。測定対象は専用artifactのみ、任意の既存PIDは引数に取らない。

## 範囲 / 構造
製品runtimeのmodule責務/依存を変えず、example/外部測定器だけの小規模toolなので独立architecture工程は不要。製品libraryへ新APIを足さない。新しい利用者向けCLI入口も無い。既存smoke13入口は維持、testで独立benchmark --smokeも実行する。

## 失敗 / 資源 / 検証
Linux以外はfail明示。事前MemAvailableを保存し、最低1GiB未満なら32端末実行前に失敗として止める。子は同時1つ、source/compiler/buildは対象外。outputはrootで選んだrepo内外の専用fileのみ、参照repoへ書かない。JSON入力が不正でもfinally子を回収する。sampler自身のPID再利用検査は既存tests、runnerはfake child/runtime不正の境界と実Node/Rust smokeで検証し、空/満historyの観測比較を検証する。ファイルlayout・timeout・終了/失敗記録は重要taskcheck。

## 受け入れ基準との対応
- AC1: extractor source/artifact manifest、ready観測、input hash、runtime条件。
- AC2: 全72trial（referenceはGC前後）のraw collector/統計、失敗を除外せず記録。
- AC3: 結果文書/親T3台帳へ予備比較と次方針、製品formal未完了を明記。
- AC4: taskchecks/cross、workspace必要checks/外部13smokeとbenchmark smoke、fresh独立最終review/local commit。端末表現最適化は次work。
