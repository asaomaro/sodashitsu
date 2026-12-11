# 判断ログ（autonomous）: sodactl 対応コマンド全体の契約・利用手順照合（T9.01.command-contract）

## D1: `agent integrations` 表出力の `grok`/`cursor` 欠落修正
- 判断: `cargo test --release --locked -p sodactl` 実行時に `agent_integrations_cli::status_table_and_json` が `grok`/`cursor` 欠落で失敗したため、`crates/sodactl/src/agent_integrations.rs`（`table()`）と `crates/sodactl/tests/agent_integrations_cli.rs` をプロトコル定義（7 エージェント）に合わせて最小修正し、`target/release/sodactl` を再ビルドした。
- 根拠: `AGENTS.md`（既存の契約不整合を放置せず最小修正し、固定 release バイナリーへ反映してスモーク検証する）。

## D2: `docs/sodactl.md` への共通契約節追記
- 判断: `docs/sodactl.md` は個別機能ごとの終了コードを記載していたが、最上部に `login`/`session`/`state`/`logout`・`SODA_TOKEN`/`SODA_SESSION`・共通終了コード（`0/1/2/3`）・非 loopback 拒否の共通契約節が欠けていたため最小追記した。
- 根拠: `T9.01.command-contract`（JSON、終了コード、失敗・取消、通常設定、利用者手順の照合）。

## D3: 所有者検査テストの実 UID 実行と進捗ベースライン維持
- 判断: `plugin_managed` の所有者検査は `AGENTS.md` 規定に従い実 UID 環境で全 209 試験を通過確認し、`docs/migration/progress.json` はベースライン定義（`note`・`legacyStatus`・`weight`）を変更せず `status`・`evidence`・`progressNote` のみ更新した。
- 根拠: `AGENTS.md`。
