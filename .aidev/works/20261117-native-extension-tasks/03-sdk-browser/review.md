# 点検記録

## 上流独立点検
### Tasks R1/R2: task_sdk_browser_tasks_doccheck
R1 should1: ACの参照元文書・節を明示する。report後に親requirements/design/architecture/researchの参照を最小追加しR2 zero。AC本文の複製やscope/依存の変更はしない。

## タスク点検ログ

### T1 R1: task_sdk_rust_taskcheck
CHECK: ok
FINDINGS: 0

Rust current5helpers/Core DTO/request16KiB/reply32KiB/hello告知/選択kind/path・既知ID照合/CallOptions/no-retryの差分を独立点検。actual author/provider/browserは後続。

### T2 R1: task_sdk_node_taskcheck
CHECK: ok
FINDINGS: 0

Node current5helpers/Core一致の値/入力snapshot/accessor・proxy拒否/16KiB・32KiB/strict status/既知IDと選択照合/no retry/TypeScriptとfreezeを独立点検。実SDKstreamの証拠とactual provider/browser未結合を分けた。

### T3 R1: task_authors_taskcheck
CHECK: findings
FINDINGS: 1
- [must] 取消要求がtimeout等で未確定になると、cached Readyのまま開始ボタンとStart送信が有効になる — 根拠: crates/extension-sdk/examples/task.rs:357、packages/extension-sdk/examples/task.mjs:56 [conv:-]

report後に両actual例processのcancel-lossを追加し、修正前named FAILEDをrust-cancel-before.log/node-cancel-before.logへ保存。Startの表示/送信にsticky取消intentを加え、手動statusでReadyならStartを抑止したまま取消の明示再要求だけを許す。取消intentと応答待ちを別flagにする。最初の修正はRustの取消ボタン判定を置換し損ね、status後も再取消を選べない実failure（primary-r2.log）を保持し、同じ意図の全条件を列挙してcancelDisabledを応答待ちへ修正した。R2で規則全体を再点検する。

### T3 R2: task_authors_taskcheck
CHECK: ok
FINDINGS: 0

sticky取消intent/応答待ち、render/実送信/手動status/再取消/文言/new resetの全規則を再点検。親design UI明確化も含む。must1は修正済みで最終reviewの件数へ混ぜない。

### T4 R1: task_browser_integration_taskcheck
CHECK: ok
FINDINGS: 0

静的Escape producer/current Host/close cleanupとbundle、private child環境のharness、actual SDK/Authority/Hub/PTY/served Vue matrix、恒久smoke/docsの差分を独立点検。test/docs-only想定から公開keyboard sourceを修正したためtaskcheck対象へ昇格した。

## Cross R1: task_sdk_browser_cross
CHECK: ok
FINDINGS: 0

current Core DTO→両SDK→作者pending/once/cancel intent/手動status/generation→actual provider/PTY/served Vue→static bridge/current head/close cleanupのタスク横断不変条件を点検。既修正mustを再掲せず、追加指摘無し。

## 最終レビュー R1: task_sdk_browser_final_review
CHECK: ok
FINDINGS: 0

別contextでc0424a6..d124ae6の価値・要件・正確性・規約・保守性を点検。committed外部smokeと527unique/31負対照、current SDK→作者→served Vue/実provider/PTY、static Escapeとprivate envを照合し追加指摘無し。taskcheckで修正済みmust1はこの件数へ混ぜない。
