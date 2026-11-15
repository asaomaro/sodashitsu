# タスク: native拡張state

## 方針 / 分割
state境界の全型consumer/StoreをT1でatomic切替する小leaf。subtask不要、root直列、task別local commit。資料・production入口T2、外部smoke/final T3（後続工程、D3）。

## リスク / 検証
clone/IO前の入力限界、missingと既存corruptの区別、strict UTF8/BOM、fail-closed/非上書き、writer/worker所有とscreen権限を重要点検。旧shared fixtureは他config/approval consumerがあるため残し、state試験は手製nativeへ。nativeunit/store/controller関連と隔離peer、全compiler/static、外部8入口smoke/fresh final。

- [x] T1: stateとStore/全key consumerをnative化する
      対象: research A1–A3/A5/A6、extension-host src/state.rs/store/state.rs/store/mod.rs/lib.rs、controller/actions.rs/reconcile.rs、tests/state.rs/state_store.rs/controller_files.rs、examples/config_smoke.rs
      依存: なし
      AC: AC1, AC2, AC3
      点検: 保存/権限/所有/公開型の重要taskcheck、native正負とretention/Store取消/非上書き/controller試験、必要な負対照、local commit
- [x] T2: production入口と資料/親進捗を同期する
      対象: research A4、extension-host examples/state_smoke.rs（新規）/Cargo、scripts/smoke/.aidev/config.yml、docs/extensions-state.md（新規）/native-json.md（cross指摘追加D4）/compat.md/extensions-rpc.md/migration/progress.md、native親tasksと現work証跡
      依存: T1
      AC: AC1, AC2, AC3
      点検: root旧state依存audit、production json-only/static、cross、local commit
- [x] T3: 外部smoke・fresh final・local着地（test/review/deliver）
      対象: 現work test-result/review/state/metrics、committed外部worktree
      依存: T2
      AC: AC1, AC2, AC3
      点検: 8production入口、独立最終review/修正再review、次config/approval/launchへ継続
