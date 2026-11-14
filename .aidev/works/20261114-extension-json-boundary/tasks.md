# タスク: JSON値と拡張応答

## 方針 / 順序 / 分割
primitive budget/quote/number→索引/walker→reply→release往復/docs→全体検証を直列に進める。T1–T3は共有protocol/資源/公開応答なので独立taskcheck後にlocal commit。T4のfixtures/docsは全体cross/finalへまとめる。T5はtest/review工程で消化する確認だけで自前製品差分なし。途中pushせず、deliver後も親T4のcontrollerへ進む。

## テスト方針 / リスク
一次照合/oracle採取はroot、別contextは内部契約/差分だけを見る。source/live/stateは不変更。prototypeとfixtureは自前temp、Nodeは試験用/既存JS拡張用だけ。budget超過で部分行が出ないこと、finite検査をwire化前のnative値と混同しないこと、deepでcall/drop stackを使わないことを確認。バグ修正はfixだけrevertの負対照とbyte一致復旧を保存する。

- [x] T1: Limits/Error/Statsとbounded emitter、UTF16 quote、f64 semantic/JSON数値
      対象: crates/protocol/Cargo.toml/src/lib.rs/src/json_values/{mod,budget,emit,number}.rs、raw_json.rs内部quote/unitsの共有、tests/json_primitives.rs、Cargo.lock、現work capture-json.mjsとfixtures/extensions/json-values.jsonのprimitive部。research A1/A3/A4/F5–F7。
      依存: なし
      AC: AC1, AC2, AC3
      点検: 独立taskcheck（共有quote/数値/予算/optional依存）、local commit
- [x] T2: validated container索引/fallible sort/flat arena反復normalizer
      対象: crates/protocol/src/json_values/{index,sort,walk,mod,budget}.rs、tests/json_values.rs、同fixture/captureのcontainer/deep/budget比較。research A1/F8/F9、architectureのframe/arena所有。
      依存: T1
      AC: AC1, AC3
      点検: 独立taskcheck（索引/順序/duplicate/資源/Drop）、local commit
- [x] T3: ext.result/ext.error builderとrequest/outbox境界
      対象: crates/extension-host/Cargo.toml/src/lib.rs/src/reply.rs、protocol/json_values/mod.rsのLimits検証/quote_text共用、tests/reply.rs、同fixture/captureの原典handle/badLine body不変extract。research A2/A3/F2–F4/F10。
      依存: T2
      AC: AC2, AC3, AC4
      点検: 独立taskcheck（id/欠落/null/escaping/LF/output枠/不正行counter）、local commit
- [x] T4: release json_boundary_smoke/Node・native fixture/docs
      対象: crates/extension-host/examples/json_boundary_smoke.rs/src/bin/fixture.rs/Cargo.toml、fixtures/process/json-boundary.mjs、scripts/smokeと対応launcher、.aidev/config.yml、AGENTS.md/README.md/docs/compat.md/docs/migration/progress.md。research A5。
      依存: T3
      AC: AC4
      点検: cross/finalへ集約、targeted smoke後local commit
- [ ] T5: 全体検証/独立review/着地（test/review工程で消化）
      対象: 現work test-result/review/evidence、fmt/clippy/allfeatures tests/default+release/外部worktree全configured smoke、source pin/oracle再採取/依存license/予算statsと制約。
      依存: T4
      AC: AC1, AC2, AC3, AC4
      点検: 自前製品差分なし。完了は親T4の全部と混同せず、local記録commit後も継続
