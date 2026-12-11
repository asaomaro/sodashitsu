# 仕様設計: 初回 Node 引継ぎ処理・旧互換フォールバック非混入の最終監査（T12.01.no-initial-migration）

## 方針
`AGENTS.md` および `docs/migration/policy.md` に基づき、本体（Rust バイナリー・組込み Vue バンドル・利用者ドキュメント）に Node 版からの初回引継ぎ処理や旧保存／旧認証形式の救済フォールバック・旧互換エンドポイントが一切混入していないことを、決定的な自動監査スクリプト `scripts/smoke_no_initial_migration.py` によって静的・動的の両面から継続検証し、進捗台帳を同期する。

## AC ごとの検証設計

### AC1: ソースツリー・組込みバンドル・利用者ドキュメント静的監査
- `scripts/smoke_no_initial_migration.py` で以下を機械検査する:
  1. `crates/` 配下の全非テスト `.rs` ファイル（`tests/`・`*_tests.rs`・`tests.rs` を除く）に禁止シンボル（`migrate_from_node`, `initial_migration`, `legacy_state`, `import_legacy`）が 0 件であること。
  2. `crates/domain/src`・`crates/persist/src`・`crates/server/src/auth` 配下の非テスト `.rs` ファイルに `serde(alias` が 0 件であること。
  3. 起動した固定 release `soda serve` から取得した組込み `/assets/app.js` に旧 Node API 経路文字列（`"/api/login"`, `"/api/session"`, `"/api/login-settings"`）が 0 件であること。
  4. `docs/migration/policy.md`・`docs/sodactl.md`・`docs/web.md`・`docs/tui.md` に対し、旧互換経路／初回引継ぎコマンドの禁止文字列（`"/api/login"`, `"/api/session"`, `"/api/login-settings"`, `"sodactl compat"`, `"migrate_from_node"`）が 0 件であること、かつ `docs/migration/policy.md` に初回引継ぎ非対象方針が明記されていることを機械検査する。

### AC2: 旧 Node HTTP/WS 経路および旧互換 CLI の実拒否検証
- 隔離 `0700` 環境で起動した固定 release `soda serve` に対し、以下 4 経路へ実 HTTP リクエストを送り、すべて HTTP `404` で拒否されることを確認する:
  - `POST /api/login`
  - `GET /api/session`
  - `GET /api/login-settings`
  - `GET /ws`
- 固定 release `sodactl compat frame-inspect --hex ""` を実行し、終了コード `2`・stdout 空・stderr JSON の `error.name == "InputError"` で拒否されることを確認する。

### AC3: 旧 Node 風の `schema_version` 欠落状態ファイル拒否と保全
- ケースごとに**独立した新規の空 `0700` 状態ディレクトリ**（`state_legacy_session` と `state_legacy_auth`、`umask 077`）を作成し、以下 2 ケースを互いに干渉せず独立検証する。いずれも固定 release `soda serve` が非 0 終了で fail-closed 拒否し、元ファイルのバイト列および `0600` 権限が変更・変換・上書き・削除されないことを確認する:
  1. `state_legacy_session/session.json` のみを配置: `{"workspaces":[{"id":"ws-1","name":"legacy"}]}`（`schema_version` 欠落）。
  2. `state_legacy_auth/auth.json` のみを配置: `{"token":"legacy-secret"}`（`schema_version` 欠落）。

### AC4: スモーク登録
- `.aidev/config.yml` の `smokeCommands` へ `python3 scripts/smoke_no_initial_migration.py` を追加し、`./scripts/aidev smoke`（11/11 本）全通過を確認する。

### AC5: 進捗台帳同期
- `docs/migration/progress.json` の `T12.01.no-initial-migration` を `status: "accepted"` へ更新（ベースライン `note`・`legacyStatus`・`weight` 不変更、`evidence`・`progressNote` 更新）、`docs/migration/progress.md` 再生成、親台帳 `.aidev/works/20261115-native-sodashitsu/tasks.md` の `T12.01` 行更新、`python3 scripts/migration-progress.py --check --previous` 通過を確認する。

## 受け入れ基準との対応
- AC1: `scripts/smoke_no_initial_migration.py` のソース・組込み `/assets/app.js`・利用者ドキュメント 4 本の静的監査。
- AC2: `scripts/smoke_no_initial_migration.py` の旧 Node 4 経路 HTTP `404` および `sodactl compat` 終了 `2` (`InputError`) 検証。
- AC3: `scripts/smoke_no_initial_migration.py` の `schema_version` 欠落 `session.json`・`auth.json` に対する fail-closed 非 0 終了＋元バイト列・`0600` 保全検証。
- AC4: `.aidev/config.yml` 登録と `./scripts/aidev smoke`（11/11 本）全通過。
- AC5: `docs/migration/progress.{json,md}`・親台帳同期および `migration-progress.py --check --previous` 通過。
