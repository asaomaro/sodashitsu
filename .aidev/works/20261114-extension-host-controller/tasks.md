# タスク: 拡張host controller

## 方針 / 順序 / 分割
state/authority→read/reconcile→atomic spawn/stop→pump/ports→管理操作/maintenance→release fixture/docs→全体検証を直列に進める。単一controllerの相互依存が強く、約25製品fileの不可分な結合としてsubtask化せず、独立点検とtaskごとlocal commitで刻む。T1–T5は状態/プロトコル/権限/保存のためtaskcheck必須、T6 fixture/docsはcross/finalへ集約、T7はtest/review工程で行う確認だけで自前製品差分なし。完了後も親T4/T5以降へ継続し途中pushしない。

## テスト方針 / リスク
原典controller.jsonのexit100/gate28/scope36/retry20はrootのAST body不変extract。独立agentは外部照合せず内部契約のみ。実store/実子のstop/変更raceはdeterministic gateとpaused timeを併用、固定sleepだけで成立を推測しない。bug修正はfixだけrevert/負対照生出力/厳密復旧で検証する。Linux以外/製品service未移植/追加の保守的拒否/OS資源の限界を明記する。単一controller/session writer前提、source/live/state不変更。

- [x] T1: state/lifecycle/UUID/UTC/snapshot/scope/authorityのモデル
      対象: crates/extension-host/Cargo.toml/src/lib.rs、controller/{mod,model}.rs（新規）、tests/controller_model.rs（新規）、Cargo.lock、fixtures/extensions/controller.json、現work oracle採取と仕様成果物。research A1/A6、architecture Core/lock/所有。
      依存: なし
      AC: AC1, AC2, AC3, AC4
      点検: taskcheck（状態/失効/UTC/UUID/scope/保有枠）、local commit
- [x] T2: 有限read/root解決/desired reconciliationとfailclosed承認
      対象: controller/reconcile.rs（新規）、model/modの結線、tests/controller_files.rs（新規）、store既存API（reconcile実装時の参照）。research A2/F2/F5/F7/F10、architecture readとPending枠。
      依存: T1
      AC: AC1, AC2, AC3, AC4
      点検: taskcheck（read分類/表公開/approval/disabled/認可再読）、local commit
- [x] T3: 最終認可とsync spawn/run登録、独立stop/closing/late exit
      対象: controller/runtime.rs（新規）、mod/model/reconcile結線、process/{mod,linux}.rs内部同期spawn/StopHandle、tests/controller_runtime.rs（新規）。research A1/A3/F1/F3/F8/F9、architecture spawn/slot/Drop。
      依存: T2
      AC: AC1, AC2, AC3
      点検: taskcheck（spawn/stop競合/UUID/runId/枠/実子終了）、local commit
- [x] T4: bounded stdout/stderr/request worker/Ports/reply/outbox/owned events
      対象: controller/{pump,ports}.rs（新規）、runtime/model/mod結線、flow/{mod,outbox}.rsのtag保持とdrop合算API、request.rsのparser証明付きRequestId Clone、tests/controller_runtime.rsのIO/service/scope cases。research A3/F6/F8/F12、architecture pool/packet/locks/mailbox/log。
      依存: T3
      AC: AC2, AC3, AC4
      点検: taskcheck（permit/async失効/部分応答/逆圧/handler deadline/所有資源）、local commit
- [x] T5: screen限定保存操作、Pending追跡とmaintenance/backoff/poll
      対象: controller/actions.rs（新規）、runtime/model/mod/reconcile/pump結線、tests/controller_files.rs/controller_runtime.rs。research A4/F4/F7/F10、architecture単一write slot/weak maintenance/全体stop。
      依存: T4
      AC: AC1, AC2, AC3, AC4, AC5
      点検: taskcheck（screen/stale/commit uncertainty/失効/poll/Drop）、local commit
- [x] T6: 実Node/nativeのrelease controller smokeと制約文書
      対象: crates/extension-host/examples/controller_smoke.rs/src/bin/fixture.rs/Cargo.toml、fixtures/process/controller.mjs（新規）、scripts/smokeとsmoke_process.py（必要時）、.aidev/config.yml、AGENTS.md/README.md/docs/compat.md/docs/migration/progress.md。research A5。
      依存: T5
      AC: AC1, AC2, AC3, AC4, AC5, AC6
      点検: fixture/docsはcross/finalへ集約、targeted release smoke後local commit
- [x] T7: 全体検証/独立最終review/着地（test/reviewで消化）
      対象: 現work test-result/review/evidence/walkthrough、workspace fmt/clippy/tests/default/release、外部worktree全configured smoke、source/oracle再採取hash/依存確認。
      依存: T6, T8
      AC: AC1, AC2, AC3, AC4, AC5, AC6
      点検: 自前製品差分なし。最後の独立review/修正再review後local着地、親の残タスクへ継続

- [x] T8: 最終reviewの空枠再評価修正と実子の負対照
      対象: controller/runtime.rsのfinished/maintenance通知、tests/controller_runtime.rsの32枠fixture共通化とnormal exit gate。
      依存: T6
      AC: AC1, AC2, AC3, AC6
      点検: taskcheck（正常Exited維持/OverLimit再評価/closing解放）、local commit後test/reviewへ戻す
