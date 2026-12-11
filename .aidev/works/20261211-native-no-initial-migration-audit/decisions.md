# 判断ログ（autonomous）: 初回 Node 引継ぎ処理・旧互換フォールバック非混入の最終監査（T12.01.no-initial-migration）

## D1: 静的＋動的の二重自動監査による継続保証
- 判断: `T12.01.no-initial-migration` を単発の手作業確認で終わらせず、`scripts/smoke_no_initial_migration.py` として `.aidev/config.yml` `smokeCommands` に組み込み、ソースツリー（965 非テスト `.rs`・4 docs）・組込み `/assets/app.js`・実 `soda` 旧 4 経路 HTTP 404・`sodactl compat` 拒否・独立空ディレクトリでの `schema_version` 欠落 `session`/`auth` fail-closed 拒否＋保全を毎回自動検証する。
- 根拠: `AGENTS.md`（初回引継ぎ・旧互換フォールバックは本体から削除し今後実装しない）。

## D2: 進捗台帳ベースライン維持と残差分離
- 判断: `docs/migration/progress.json` はベースライン定義（`note`・`legacyStatus`・`weight`）を変更せず、`T12.01.no-initial-migration` の `status`・`evidence`・`progressNote` のみ更新し、`T12.01.product-acceptance` と `T12.01.final-review` は `remaining` を維持する。
- 根拠: `AGENTS.md`。
