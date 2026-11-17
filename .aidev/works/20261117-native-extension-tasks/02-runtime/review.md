# 点検記録

## タスク点検ログ
### T2 R1: task_runtime_owner_taskcheck
CHECK: ok
FINDINGS: 0

ownerの非起動PreparedStart、actual blocking closureへのInitialLaunch所有、direct program/argv/cwd上書き、既存ExitObserver/StateFiles lease再利用。一次source/CLI照合はroot担当。初回の余計な講評を含む返却は解釈せず、同じ点検を形式だけ補正して受領した。再点検のroundに数えない。

### T1 R1: task_runtime_prepare_taskcheck
CHECK: ok
FINDINGS: 0

対象305fc9e以降のprepare producer全差分、Source/private binding一般化とartifact consumer、Hostによる実所有/停止とScreenPortsの4method内部dispatch、Core16KiB params/32KiB status reply。actual実行/Hub/start/5methods告知とSDK/UIは後続。root一次source照合と独立contextのcorrectness/規約点検を分離した。親designのD8更新もtask_design_boundary_recheckによる文書内部再点検R2で0件。

### T3 R1: task_runtime_hub_taskcheck
CHECK: findings
FINDINGS: 1
- [should] 通常publication競合のBusyをsweepが失効と誤認する — 根拠: crates/server/src/runtime/tasks/targets.rs:95、crates/server/src/runtime/tasks/mod.rs:265 [conv:-]

report後に修正。sweepはBusyを再検査へ延期し、Internalはfaultのため伝播、実失効だけcancelへ結ぶ。同期barrierの追加回帰testは修正前Failed/Ready不一致でnamed FAILED（t3/sweep-before.log）。実装規則を再点検R2へ提示する。

### T3 R2: task_runtime_hub_taskcheck
CHECK: ok
FINDINGS: 0

R1修正规則と関連不変条件を再点検済み。親architecture R2で直したmetadata-only queue/ready・queued保持/dequeue時guard外moveの文書と実装も点検範囲に含めた。

### T4 R1: task_runtime_provider_taskcheck
CHECK: ok
FINDINGS: 0

actual ScreenPorts5methods/現在AuthorityとboundHub/Clients/closedrecords、private NDJSON→Hub/PTY、noAllow/未接続時の非作用、lifecycle所有と恒久--tasks入口の差分を独立点検。SDK/servedVueは03/親で検証する。

## Cross R1: task_runtime_cross
CHECK: ok
FINDINGS: 0

T1 actual target/finite prepare→T2 opaque launch/resources→T3 shared metadata Hub/save/current commit→T4actual provider告知/dispatch/stopを横断点検。guard/drop・expiry/unknown・所有接続の追加指摘無し。

## 最終独立レビュー R1: task_runtime_final_review
CHECK: ok
FINDINGS: 0

fresh contextが製品差分dca5561..7509751を02担当の要件/価値/正確性/規約/保守性で点検。server247＋Core29 unique276、26負対照/修正前失敗、実NDJSON/Hub/PTY、外部committed release --tasksとactual binary HTTP/WS/TLS GO、25本config完全復元、未結合SDK/browser穴も照合。must0/should0/nit0、人間review未実施。タスク点検で修正したshould1はこのレビュー件数へ混ぜない。rootの一次source/CLI/FS/PTY/persist照合を独立contextへ代行させていない。
