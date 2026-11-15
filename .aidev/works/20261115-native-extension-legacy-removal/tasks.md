# タスク: 旧拡張artifact撤去

## 分割 / 順序
root直列、task別local commit。未使用moduleと専用試験の削除は単独検証可能なT1。T2はcurrent資料、T3はtest/review/deliverで消化（D2）。途中pushなし、leaf完了で停止せず親T3へ。

## リスク / テスト方針
通常Node/native実行、OS非UTF8値、credential scrub、flowとqueue/permit、保存/取消/失効は不変更。旧fixtureを手製入力へ変換するhelperを作らない。nativeflow/env正負、allconsumercompiler/static、旧参照root監査。重要T1だけtaskcheck、doc T2はcross、fresh finalと外部13smoke。新runtime修正がないためfix-only負対照なし。

- [x] T1: 未使用旧実装・fixture/generatorと旧受入を削除
      対象: research A1–A4、host src/config/*.rs/src/approval.rs、protocol/src/raw_json.rs、fixtures/extensions/*.json、scripts/generate-launch-oracle.mjs、host tests flow_rate/flow_outbox/launch_environment、persist/src/lock.rs冒頭comment、scripts/smoke --contracts/help
      依存: なし
      AC: AC1, AC2
      点検: 削除/受入/credential環境の重要taskcheck、nativeflow/env/必要host試験、allconsumer compiler/clippy/fmt/root audit、local commit
- [ ] T2: current資料と親進捗を同期
      対象: research A5、docs compat/native-json/extensions-rpc/extensions-state/extensions-registration/extensions-trust、docs/migration progress/contracts、native親tasks、現work証跡
      依存: T1
      AC: AC1, AC2
      点検: current残存範囲/root auditとcross、local commit
- [ ] T3: 外部smoke・fresh final・local着地（test/review/deliver）
      対象: 現worktest-result/review/state/metrics、committed外部worktree、native親T2状態
      依存: T2
      AC: AC1, AC2
      点検: native13入口、独立final/修正再review、local着地、親T2完了から端末整理へ継続
