# タスク: サーバ拡張ランタイム

## 方針 / 順序
3taskを直列実装。中規模・共同結線で30product files未満を見込むためsubtask化しない。rootが実装と一次source確認、独立contextは点検だけ。T1/T2は状態・権限・終了所有を変えるのでtaskcheck、T3は当初test/doc中心だったがcross R1とroot点検の製品修正を含むため、D9/D10に従い重要taskcheckも実施する。全task個別local commit、途中pushなし。leaf後も親T7の残作業へ継続する。

## リスク / 留意点
HTTP接続取消で管理futureをdropしない。停止/abortでもcontroller IOが残る間state leaseを保持する。watchのeventual性を業務副作用認可へ転用しない。Nodeなし時nativeを巻き込まない。実HOME/state/稼働server/参照repoは不変更。

## テスト方針
scoped Rust server/host tests、fmt/clippy。T1は空登録の起動停止・snapshot変換、停止中のaccepted future/abort ownershipを重要検証。T2は認証/Host/Origin/厳密入力・key/busy、caller取消後管理完了。T3は実native/Node hello/requestとpane更新、登録変更とproject未承認、run置換、reap/再起動の統合。外部committed worktreeで独立target、実asset一致を検査して既存server/web/topologyと追加拡張smoke。rootの全体検証を理由なく二重実行しない。修正から追加した回帰ケースはfix-only負対照→実build失敗→厳密復元→正対照、原ログを保存。

## チェックリスト
- [x] T1: 拡張ownerを実サーバの起動・domain・終了へ接続
  対象: research A1–A4 `crates/server/Cargo.toml` runtime依存、`runtime/storage.rs::StateFiles` path getter、新規`runtime/extensions.rs::{Host,Worker,Guard}`とunit、`runtime/mod.rs::{Shared,Server::start}`、`runtime/transport.rs::run` drain
  依存: なし
  AC: AC1, AC2, AC3, AC6, AC7
  検証: 空登録起動/停止・snapshot UUID/所属、実行中管理の停止/取消所有、owner abort後cleanup/lease。重要taskcheck後local commit。
- [x] T2: 認証HTTPの観測・ログ・再読込・再起動を接続
  対象: research A5/A6 `runtime/http.rs::{router,authenticated,operation_error}` と新規入力/handler、`runtime/extensions.rs::{call,Operation,view}`、`crates/server/tests/extension_runtime.rs` HTTP fixture
  依存: T1
  AC: AC2, AC4, AC5, AC6, AC7
  検証: 正常/未認証/失効/Host/Origin/query/body/unknown fields/key、一覧/log上限・busy・caller取消。重要taskcheck後local commit。
- [x] T3: 実native/Nodeとscope・終了の統合検証、文書・smoke
  対象: research A6/A7 `crates/server/tests/extension_runtime.rs`/`extension_runtime/peers.rs`（D6の明示test-support）、`crates/extension-host/src/bin/fixture.rs`に製品汎用pane観測peer mode、新規`fixtures/process/server-extension.mjs`、`scripts/smoke`新規extensionsモード、`.aidev/config.yml` smoke追加、`docs/extensions-{host,rpc}.md`・`docs/migration/progress.md`と親T7残範囲、本work証跡
  依存: T2
  AC: AC1, AC2, AC3, AC4, AC5, AC6, AC7
  検証: 実binary/current登録・hello/features/panes/unsupported、user/project scope・pending、reload追加/変更/削除、対象runのみrestart、管理取消/終了reap。D9/D10のLog副作用除去・非UTF8診断を`runtime/extensions.rs`で修正し、負対照/重要taskcheck後cross R2へ。local commit。

## 全体ゲート
crossは認証再検査・accepted operation/停止/lease・domain scopeの横断不変条件だけを点検。test→外部committed worktree smoke→fresh final review→修正時はtestと差分再review→strict verify→local deliver。親T7全体は設定/承認/配布/業務サービス完了まで未完のまま。
