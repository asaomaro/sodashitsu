# タスク: 旧JSON正規化の撤去

## 分割 / 順序
単独検証可能な未使用module削除の小leaf。subtask不要、root直列、taskごとlocal commit。T3はtest/review/deliverで消化（D2）。

## リスク / テスト方針
raw_json/float_roundtrip/標準JSON/frames/RPCは残す。代替API/aliasなし。root consumer/lock監査、native25試験、全consumer compiler/static、重要T1taskcheck、資料のみT2はcross、外部7入口smokeとfresh final。旧oracleは実行しない。

- [x] T1: 旧moduleと専用feature/依存/試験入力を削除
      対象: research A1–A3、crates/protocol/src/json_values/*.rs、src/lib.rs、Cargo.toml、Cargo.lock、tests/json_values.rs/json_primitives.rs、fixtures/extensions/json-values.json
      依存: なし
      AC: AC1, AC2
      点検: 公開API/依存削除の重要taskcheck、root全consumer監査、native25試験/workspace compiler、local commit
- [x] T2: current資料と親進捗を同期
      対象: research A4、docs/native-json.md/extensions-rpc.md/compat.md/migration/progress.md、親native-sodashitsu tasks、現work証跡
      依存: T1
      AC: AC1, AC2
      点検: clippy/fmtとcross、local commit
- [x] T3: 外部smoke・fresh final・local着地（test/review/deliver）
      対象: 現work test-result/review/state/metrics、committed外部worktree
      依存: T2
      AC: AC1, AC2
      点検: 既存7production入口、独立最終review、履歴維持local deliver、次configへ継続
