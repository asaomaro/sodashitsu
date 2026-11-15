# タスク: native登録core

## 方針 / 分割
root直列。恒久的coreの単独検証leafでsubtask不要。次workのnative承認coreと全consumer結線で旧moduleを削除し、本leafだけで削除済みとしない。T1実装、T2production/資料、T3後続test/review/deliver（D2）。task別local commit。

## リスク / 検証
private validated型のDeserialize bypass/可変公開を避ける。実行先の推測/shell/旧alias/旧型bridgeを作らない。defaultとnull、canonical膨張、scope/全上限、main_viewと追加viewsの通常機能が重要。native手製正負/compile全consumer/static、T1重要taskcheck、T2資料/試験入口はcross、外部9入口smoke/fresh final。

- [x] T1: native登録coreと手製試験を実装
      対象: research A1–A5、extension-host src/registration.rs（新規、必要時private wire/validationへ分割）、lib.rs/Cargo.toml/Cargo.lock、tests/registration.rs（新規）
      依存: なし
      AC: AC1, AC2
      点検: 公開型/shape/scope/budget/Debugの重要taskcheck、native境界/正負、全consumer compile、local commit
- [x] T2: production入口とcurrent資料/親進捗を同期
      対象: research A6、examples/registration_smoke.rs（新規）/Cargo、scripts/smoke/.aidev/config.yml、docs/extensions-registration.md（新規）/migration/progress.md、native親tasksと現work証跡
      依存: T1
      AC: AC1, AC2, AC3
      点検: root旧依存なしaudit、registration-only production/static、cross、local commit
- [ ] T3: 外部smoke・fresh final・local着地（test/review/deliver）
      対象: 現worktest-result/review/state/metrics、committed外部worktree
      依存: T2
      AC: AC1, AC2, AC3
      点検: 9production入口、独立final/修正再review、次承認core/consumer切替へ継続
