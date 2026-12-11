# 要件定義: 初回 Node 引継ぎ処理・旧互換フォールバック非混入の最終監査（T12.01.no-initial-migration）

## 目的
`docs/migration/progress.json` の未受入段階 `T12.01.no-initial-migration`（最終成果物に初回Node引継ぎ処理がないことを確認する）について、製品ソースツリー（`crates/` の全非テスト Rust ソース・永続化／認証クレートの `serde(alias`・`docs/migration/policy.md` ほか利用者ドキュメント）および固定 release バイナリー（`soda`・`sodactl`・組込み `/assets/app.js`）に Node 版からの初回引継ぎ・旧保存／旧認証形式の救済フォールバック・旧 HTTP/WS/CLI 互換経路が存在しないことを静的監査と実起動スモークで検証し正式受入する。

## スコープ
- 対象:
  1. ソースツリー・ドキュメント静的監査:
     - `crates/` 配下の全非テスト `.rs` ファイルに初回 Node 引継ぎシンボル（`migrate_from_node` / `initial_migration` / `legacy_state` / `import_legacy`）が存在せず、`crates/domain/src`・`crates/persist/src`・`crates/server/src/auth` に `serde(alias` が一切存在しないこと。
     - `docs/migration/policy.md`・`docs/sodactl.md`・`docs/web.md`・`docs/tui.md` に旧 Node 経路（`/api/login`・`/api/session`・`/api/login-settings`・`sodactl compat`）や Node 初回自動引継ぎを案内する記述が無いこと。
  2. 固定 release バイナリー（`target/release/soda`・`target/release/sodactl`）による隔離実起動スモーク `scripts/smoke_no_initial_migration.py` の作成と `.aidev/config.yml` `smokeCommands` 登録:
     - 組込み配信の `/assets/app.js` に旧 Node API 経路（`"/api/login"`・`"/api/session"`・`"/api/login-settings"`）が含まれないこと。
     - 実 `soda serve` が旧 Node HTTP/WS 経路（`POST /api/login`・`GET /api/session`・`GET /api/login-settings`・`GET /ws`）をすべて HTTP `404` で拒否すること。
     - 実 `sodactl` が旧互換サブコマンド（`sodactl compat frame-inspect --hex ""`）を終了コード `2`（`InputError`）で拒否すること。
     - 隔離 `0700` 状態ディレクトリへ Node 版風の `schema_version` 欠落 `session.json`（例: `{"workspaces":[{"id":"ws-1","name":"legacy"}]}`）または `schema_version` 欠落 `auth.json`（例: `{"token":"legacy-secret"}`）を配置した場合、`soda serve` が推測救済・変換を行わず fail-closed（非 0 終了）で拒否し、対象ファイルのバイト列と `0600` 権限を無変更保全すること。
  3. `docs/migration/progress.json`（`T12.01.no-initial-migration` → `accepted`、`evidence`・`progressNote` 更新、ベースライン定義不変）・`docs/migration/progress.md`・親台帳 `.aidev/works/20261115-native-sodashitsu/tasks.md` の同期。
- 非対象（残差として明記）:
  - 全製品での AC1〜AC17 統合受入（`T12.01.product-acceptance`）および最終独立レビュー・記録照合（`T12.01.final-review`）は別段階として `remaining` を維持する。
  - 現行 Rust 版自身の通常保存・復元・更新（`schema_version: 1`）は製品機能であり本監査で排除しない。

## 受け入れ基準
- [ ] AC1: `crates/` 全非テスト `.rs` に初回 Node 引継ぎシンボルが存在せず、`crates/domain/src`・`crates/persist/src`・`crates/server/src/auth` に `serde(alias` が一切存在せず、組込み配信 `/assets/app.js` および主要利用者ドキュメント（`docs/migration/policy.md`・`docs/sodactl.md`・`docs/web.md`・`docs/tui.md`）にも旧 Node API／旧互換案内が含まれないことを `scripts/smoke_no_initial_migration.py` で確認できる。
- [ ] AC2: 隔離 release `soda serve` が旧 Node 経路（`POST /api/login`・`GET /api/session`・`GET /api/login-settings`・`GET /ws`）をすべて HTTP `404` で拒否し、release `sodactl compat frame-inspect --hex ""` が終了コード `2`（`InputError`）で拒否されることを `scripts/smoke_no_initial_migration.py` で確認できる。
- [ ] AC3: 隔離 release `soda serve` に対し、`schema_version` 欠落の旧 Node 風 `session.json` および `auth.json` を配置した起動がいずれも fail-closed（非 0 終了）で拒否され、推測救済・上書きを行わず元バイト列と `0600` 権限が無変更保全されることを `scripts/smoke_no_initial_migration.py` で確認できる。
- [ ] AC4: `scripts/smoke_no_initial_migration.py` を `.aidev/config.yml` `smokeCommands` に登録し `./scripts/aidev smoke`（11/11 本）が全通過する。
- [ ] AC5: `docs/migration/progress.json`（`T12.01.no-initial-migration` → `accepted`、`evidence`・`progressNote` 更新、ベースライン定義不変）・`docs/migration/progress.md`・親台帳 `.aidev/works/20261115-native-sodashitsu/tasks.md` を同期し、`python3 scripts/migration-progress.py --check --previous` を通過する。
