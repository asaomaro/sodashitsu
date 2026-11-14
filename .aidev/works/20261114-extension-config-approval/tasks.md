# タスク: 拡張設定と承認

## 方針 / 順序 / 分割
protocol/Unicode→config schema→純粋approval/state→共通persist別work→file/root→approval/state store→smoke/docs→test/reviewの直列。共通persistは単独検証/着地可能な別workにし、ここをsubtask家族へ変えない。別workへ移る時も未完了項目を残し、deliver後このcurrentへ戻る。純粋領域もprotocol/安全境界なのでT1–T5に独立taskcheck、T6のfixture/docsはcross/finalへ集約。各task点検/関連test後local commit、途中pushなし、履歴保持、完了後も次workへ継続。

## テスト方針 / リスク
原典oracleと新Rustを比較し、file/storeは一時dirのみ。未来版/破損/読めないfileを実行側へ倒さない。非ISO atで自動trimが必要なら明示拒否しdata保持（D3）。元source/live/stateは不変更。source/crypto docs等の一次照合はrootだけ。共通persistはT4に入る前に別workのdeliver/contract/test-resultをrootが確認し記録する（まだ別work未作成のためstate dependsOnへ架空slugを刻まない）。

- [x] T1: borrowed array訪問/UTF16 JSON書出しとUnicode拒否表
      対象: crates/protocol/src/raw_json.rs/tests/raw_json.rs、crates/extension-host/src/config/unicode.rs、config/mod.rs/lib.rs/Cargo.toml最小feature、fixtures/extensions/config-approval.json、現work capture-config.mjs/generate-unicode.py。research A1/A4/F2/F3。
      依存: なし
      AC: AC1, AC3
      点検: 独立taskcheck（共有JSON/Unicode/上限）、local commit
- [x] T2: extensions.jsonのstrict schema/default/diagnosticとtyped ValidatedEntry
      対象: crates/extension-host/src/config/{mod,fields,schema}.rs、tests/config.rs、fixtures/extensions/config-approval.json/capture-config.mjs追加境界、Cargo.toml（config/json）。research A1/F1–F3。
      依存: T1
      AC: AC1
      点検: 独立taskcheck（設定/許可入力）、local commit
- [x] T3: digest/instance key/ApprovalSet/ordered Stateの純粋model
      対象: crates/extension-host/src/approval.rs/state.rs/lib.rs/Cargo.toml、tests/approval.rs/state.rs、config/fields.rs共用判定、Cargo.lock。research A3/F7–F9/F12。
      依存: T2
      AC: AC3, AC4
      点検: 独立taskcheck（承認鍵/保存schema）、local commit
- [x] T4: bounded設定file読込とcanonical project root解決
      対象: crates/extension-host/src/store/{mod,config,root}.rs、Cargo.toml（store/persist）、tests/config_files.rs/project_root.rs/store_common、capture-config.mjs/fixtures/extensions/config-approval.jsonのfile/root oracle追加。research A2/A4/F4–F6。
      依存: T3
      AC: AC2
      前提: 別workで共通persistを実装/検証/deliverし、公開contractとtestsをこのworkへ参照記録する。
      点検: 独立taskcheck（OS file/所有/permission/race）、local commit
- [x] T5: approval/stateの実store、lock/commit結果とbusyを結線
      対象: crates/extension-host/src/store/{approval,state,mod}.rs、tests/approval_store.rs/state_store.rs。research A3/A4/F8–F13、architecture operation契約。
      依存: T4
      AC: AC3, AC4
      点検: 独立taskcheck（保存/同時更新/取消/fail closed）、local commit
- [x] T6: release config_smoke/fixtures/docs、残る上位host責務を明記
      対象: crates/extension-host/examples/config_smoke.rs/Cargo.toml、scripts/smoke/smoke_config.py、.aidev/config.yml、AGENTS.md/README.md/docs/compat.md/docs/migration/progress.md。research A5。
      依存: T5
      AC: AC5
      点検: cross/finalへ集約、targeted smoke後local commit
- [ ] T7: 全体検証/独立最終review/着地（test/review工程で消化）
      対象: 現work test-result/review/evidence、fmt/clippy/allfeatures tests/default+release/外部worktreeの全configured smokes、source hash/HEADclean/oracle再採取。
      依存: T6
      AC: AC1, AC2, AC3, AC4, AC5
      点検: 自前製品差分なし。全体完了と混同せず記録commit後継続
