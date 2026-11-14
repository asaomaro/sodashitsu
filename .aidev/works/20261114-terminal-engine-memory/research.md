# 調査: 端末エンジン実メモリ

## 調査の問い
Q1: 実保持履歴と原典だけを読み込む最小対象は何か。Q2: PSS比較の事実と正式性能との差は何か。Q3: 再現可能な計測器の起点はどこか。

## 判明した事実
- F1: 原典Mirror.ts:99 constructorはheadless Terminal+SerializeAddon、query/metadata callbackを持つ。Mirror6は既定幅。TUI PaneTerminalのUnicode11 addon設定だけを同エンジンへ適用したprofile11は文字幅比較のproxyであり、TUI製品processそのものではない。前work capture-query-metadata.mjs:16–34はTS ASTで元宣言を抽出できる。rootが原典HEAD/cleanを再確認しprobe生成、測定子processにはTSを読み込んでいない。
- F2: 現Session::new/config default（crates/terminal/src/lib.rs:50）は132×43/5000行/finite journalを持つ。view.rs:126/history_linesと177/normalで保持数を借用観測できる。writeは入力を各Sessionのjournalへ所有するため、今回732000byte/Sessionも候補PSSへ含む。製品liveには未採用。
- F3: tools/perf/sample_linux.py:33/snapshot,52/collectは明示PID/startTimeを検証しsmaps_rollupのPSS/RSS/CPUを記録する。失敗はfragment内trial.failureで返すためrunnerはそれも判定する必要がある。正式protocol.pyはwarmup60秒/180秒×3・製品roleを要求するので今回のengine結果はその形式へ合格として投入しない。
- F4: 予備probeはMirror6/1・32個、各132×43/history5000をREADYで確認。inputは120ASCII x+CRLFを6000行（732000byte）。Nodeは--expose-gcで2回GC後、Rustreleaseはfinite journal込み。3×50ms/100ms warmupに限る。preliminary-memory.jsonにOS/runtime/成果物hash/collector/raw/exitを保存した。PSSは1個でreference42.47MiB/candidate17.89MiB、32個でreference416.63MiB/candidate524.69MiBだった。単発・片profileの予備結果で正式性能ではない。全生成子process正常終了、live無変更。
- F5: rootLinux環境はMemAvailable約9.7GiB、cgroupv2/init.scope memory.max=max。一般の/sys/fs/cgroup/memory.maxは存在しない。隔離して逐次1process（最大約525MiB）ずつ実行できた。/proc/meminfo/cgroupの値は環境として実行時にも記録すべき。
- F6: native grid/storage.rs:11/initializeは追加1000行単位でRowを作る。5000行充填時の余剰を一律1000行とは断定できない。Cell24bytes/Row40bytesというABI値をPSSへ読み替えず、上記実測を採用リスクの根拠にする。

## 影響範囲
tools/perfの計測器/Node抽出器、terminalの終了するrelease example、証跡とdocs/migration。端末本体の表現/機能は変更しない。

## 実現性 / リスク
実測は可能で32端末では候補が大きい。3反復・0/5000履歴・1/9/32・2幅profileで傾向を確認してから内部表現最適化を次workに分ける。Node GC後の保守的な比較と通常GCの差を明記する。有限journal分を引いて「実測」と呼ばない。GC無し観測も同じchildで別phaseとして残せばNodeのGC影響が判別できる。

## 実装アンカー
- A1: tools/perf/sample_linux.py:33/52 — collector。失敗値の扱いまで読む。
- A2: tools/compat/terminal/capture-query-metadata.mjs:16–34、query-metadata-sources.json — immutable frozen extraction/hashガードの既存手順。変更しない。
- A3: crates/terminal/src/lib.rs:34/50/Session::write、view.rs:124/177 — 候補生成/入力/保持数。新example crates/terminal/examples/engine_memory.rsへ実装。
- A4: 本work probe/src/main.rs/extract-probe.mjs/preliminary-run.py — 予備検証。Node子code生成後はTS親processを終了してから測定。
- A5: docs/migration/progress.md、親tasksT3、docs/migration/performance.md — 完成と混同しない結果記録先。

## 実装時の注意
実測childでsource/compilerを読み込まない。Node11はMirrorへwidth addonを適用したproxyと記す。最終runnerはready timeout/EOF/JSON/履歴/exit/failure/startTimeを検査し、作ったchildだけをfinally終了する。空状態からhistoryまで1process内の段階計測にするとbaseline差も見えるが、各caseの独立反復を保つ。raw結果を上書きして失敗を消さない。

## design への申し送り
32端末の予備差約26%増は最適化検討の強い信号。正式全体30%減の合否は未判定。GC後に加えてGC前PSSも観測し、保持データ差をrunnerで再現する。通常/代替、payload/attributes等は今回のhistoryASCII単体以外へ一般化しない。
