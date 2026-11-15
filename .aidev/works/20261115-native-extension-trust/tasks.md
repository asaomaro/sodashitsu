# タスク: native trust core

## 方針 / 分割
root直列、native登録を使う恒久的pure coreの小leaf、subtask不要。旧consumerへbridgeを作らず、次workの全consumer直接切替で旧approval/config/launchを削除する。T3は後続test/review/deliverで消化（D3）、task別local commit。

## リスク / 検証
全field/scope/root fingerprint、単一decision、同digest deny、previousが許可に混入しないこと、観測lookup非変異、snapshot整合/u64/strict field/全予算/immutableが重要。clone前入力検査/失敗時元値保全、上限時非間引き、標準JSON/固定error/Debugを手製native試験。T1taskcheck、T2cross、全consumer compiler/static、外部10入口/fresh final。

- [x] T1: native trust coreと手製試験を実装
      対象: research A1–A5、extension-host src/trust.rs（新規、必要時private wireへ分割）、src/registration/mod.rsのnative id validator crate内再利用（必要時）、lib.rs/Cargo.toml/Cargo.lock、tests/trust.rs（新規）
      依存: なし
      AC: AC1, AC2
      点検: 公開型/承認/shape/scope/hash/budgetの重要taskcheck、native正負/境界/元値保持/compile-fail、全consumer compiler、local commit
- [x] T2: production入口と資料/親進捗を同期
      対象: research A6、examples/trust_smoke.rs（新規）/Cargo、scripts/smoke/.aidev/config.yml、docs/extensions-trust.md（新規）/extensions-registration.md/migration/progress.md、native親tasksと現work証跡
      依存: T1
      AC: AC1, AC2, AC3
      点検: root旧型/reader依存不在audit、trust-only production/static、cross、local commit
- [x] T3: 外部smoke・fresh final・local着地（test/review/deliver）
      対象: 現worktest-result/review/state/metrics、committed外部worktree
      依存: T2
      AC: AC1, AC2, AC3
      点検: 10production入口、独立final/修正再review、旧Store/controller/config/approval/launchの直接切替へ継続
