# タスク分解: 初回 Node 引継ぎ処理・旧互換フォールバック非混入の最終監査（T12.01.no-initial-migration）

## タスク
- [x] T1: 静的＋動的自動監査スモーク `scripts/smoke_no_initial_migration.py` 作成・実行
      AC: AC1, AC2, AC3
      検証: `scripts/smoke_no_initial_migration.py` で (1) `crates/` 全非テスト `.rs` 禁止シンボル 0 件、`crates/domain/src`・`crates/persist/src`・`crates/server/src/auth` の `serde(alias` 0 件、組込み `/assets/app.js` 旧経路 0 件、利用者ドキュメント 4 本の禁止文字列 0 件＋`policy.md` 方針確認、(2) 実 `soda serve` 旧 Node 4 経路 HTTP `404`・`sodactl compat` 終了 `2` (`InputError`)、(3) 独立空 `0700` ディレクトリ 2 件での `schema_version` 欠落 `session.json`・`auth.json` の fail-closed 非 0 終了＋元バイト列・`0600` 保全を検証し exit 0 を確認する。
- [x] T2: `.aidev/config.yml` 登録と `./scripts/aidev smoke` 全通過確認
      AC: AC4
      検証: `.aidev/config.yml` の `smokeCommands` へ `python3 scripts/smoke_no_initial_migration.py` を登録し、`./scripts/aidev smoke`（11/11 本）全通過を `test-result.md` へ記録する。
- [x] T3: 進捗台帳・親台帳の同期と `cross` 点検
      AC: AC5
      検証: `docs/migration/progress.json`（`T12.01.no-initial-migration` → `accepted`、`evidence`・`progressNote` 更新、ベースライン定義不変）・`docs/migration/progress.md`・親台帳 `.aidev/works/20261115-native-sodashitsu/tasks.md` を同期し、`python3 scripts/migration-progress.py --check --previous` 通過と独立 `cross` taskcheck を確認する。

## 変更箇所と検証の対応
| 変更箇所 | 壊れ得る利用操作 | 確認する試験 |
| --- | --- | --- |
| `scripts/smoke_no_initial_migration.py`・`.aidev/config.yml` | 初回 Node 引継ぎ非混入監査・全スモーク実行 | `python3 scripts/smoke_no_initial_migration.py`、`./scripts/aidev smoke` |
| `docs/migration/progress.{json,md}`・親台帳 | 進捗集計・ベースライン定義整合 | `python3 scripts/migration-progress.py --check --previous` |
