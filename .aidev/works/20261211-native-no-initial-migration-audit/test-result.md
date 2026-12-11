# テスト結果: 初回 Node 引継ぎ処理・旧互換フォールバック非混入の最終監査（T12.01.no-initial-migration）

## 実行したもの
- 対象 HEAD: `bed5a983`（`feature/native-no-initial-migration-audit` 未コミット差分あり）
- 固定 release バイナリー（`soda` SHA `adda83c3d5e0f68db9d706556998c6ccc638b3731bbeb88bf44257fb16a6e267`、`sodactl` SHA `24f2a31a3b873f2fcc7f88c12be7ac6eaa13103238bfadec4de97b36f5c3a375`）による `python3 scripts/smoke_no_initial_migration.py` — exit 0
  - `ok no initial migration audit (965 non-test .rs, 4 docs, embedded app.js, 4 legacy routes=404, sodactl compat=2, unversioned session/auth fail-closed+preserved)`
- `python3 scripts/migration-progress.py --check --previous /tmp/progress-prev.json` — exit 0（`受入重み 57.22/67 (85.4%)、完全受入 46/67 (68.7%)、段階: 受入済み 154/225 件`）

## 受け入れ基準ごとの判定
- AC1: pass — `crates/` 全 965 非テスト `.rs` ファイルに禁止シンボル 0 件、`crates/domain/src`・`crates/persist/src`・`crates/server/src/auth` に `serde(alias` 0 件、組込み `/assets/app.js` に旧 Node API 経路文字列 0 件、主要 4 ドキュメントに禁止語 0 件＋`docs/migration/policy.md` 非対象方針記載を確認。
- AC2: pass — 実 `soda serve` で `POST /api/login`・`GET /api/session`・`GET /api/login-settings`・`GET /ws` がすべて HTTP `404` 拒否され、`sodactl compat frame-inspect --hex ""` が終了コード `2`・stdout 空・`InputError` JSON で拒否されることを確認。
- AC3: pass — 独立した空 `0700` ディレクトリ 2 件（`state_legacy_session`・`state_legacy_auth`）へ配置した `schema_version` 欠落の旧 Node 風 `session.json`・`auth.json` に対し、いずれも `soda serve` が非 0 で fail-closed 拒否し、元バイト列および `0600` 権限が無変更保全されることを確認。
- AC4: pass — `.aidev/config.yml` へ `python3 scripts/smoke_no_initial_migration.py` を登録し、`./scripts/aidev smoke`（11/11 本、下記参照）を通過。
- AC5: pass — `docs/migration/progress.json`（`T12.01.no-initial-migration` → `accepted`、`evidence`・`progressNote` 更新、ベースライン定義不変）・`docs/migration/progress.md`・親台帳 `.aidev/works/20261115-native-sodashitsu/tasks.md` を同期し、`python3 scripts/migration-progress.py --check --previous` を通過。

## 失敗の証跡
なし（全静的・動的監査 PASS）。

## 起動確認（smoke）
`./scripts/aidev smoke`（11 本すべて pass、exit 0、所要 1m13s）:
```text
smoke: 20261211-native-no-initial-migration-audit
$ python3 scripts/migration-progress.py --check
OK: 受入重み 57.22/67 (85.4%）、完全受入 46/67 (68.7%)。行内訳: 完全 46、部分 20、未受入 1。段階: 受入済み 154/225 件（件数は参考値。重み率の分母は行数）
$ node scripts/smoke_web_design_parity.mjs
ok embedded web design parity smoke (20 assets, 5x404, login, PTY x2, screens, settings, reload, mobile, pageErrors=0, legacy=0)
$ node scripts/smoke_web_usage_and_controls.mjs
ok web usage and controls smoke (Codex quota 12.5%/Plus rendered, 0 fabricated agent rows, SmokeGroup + 2 tabs persisted & sodactl-verified, PTY x2, pageErrors=0, legacy=0)
$ node scripts/smoke_web_settings.mjs
ok web settings smoke (theme=catppuccin-latte+buttonTheme=actions+display+notify persisted & DOM-reflected across reload, agent integrations live, PTY ok, pageErrors=0, legacy=0)
$ node scripts/smoke_web_mobile_and_a11y.mjs
ok web mobile and a11y smoke (desktop ARIA/keyboard Space+Escape focus return/PTY, mobile 390x844 PanePicker/Dashboard/ExtraKeys/Graph/Settings/PTY, pageErrors=0, legacy=0)
$ python3 scripts/smoke_workspace_organization.py
ok workspace organization smoke (CLI CRUD/reorder/collapse/delete/auth=3, TUI Ctrl+B U/Esc/PTY return, restart persistence)
$ python3 scripts/smoke_additional_agents.py
ok additional agents smoke (WS unauth=401, agent_sessions/conversation stale-run, sodactl agent usage, Codex quota+cache+cost, statusline-run)
$ python3 scripts/smoke_state_schema_boundary.py
ok state schema boundary smoke (session v2/unknown/corrupt fail-closed+preserved, auth v2 fail-closed+preserved, v1 recovery UUID intact)
$ python3 scripts/smoke_sodactl_command_contract.py
ok sodactl command contract smoke (exit 2 input/non-loopback, exit 3 auth/logout-revocation, exit 0 single-line JSON across login/session/8 mgmt/logout/debug)
$ python3 scripts/smoke_no_initial_migration.py
ok no initial migration audit (965 non-test .rs, 4 docs, embedded app.js, 4 legacy routes=404, sodactl compat=2, unversioned session/auth fail-closed+preserved)
$ SODA_TEST_FIXED_BIN_DIR="${SODA_TEST_FIXED_BIN_DIR:-$PWD/target/release}" ./scripts/smoke --graph-cli
ok graph CLI controls, server revisions, stopped pane, JSON reads, and real PTY input
smoke: pass (exit 0, 11 本)
```

## 未検証の穴（skip / 環境不足）
- 全製品での AC1〜AC17 統合受入（`T12.01.product-acceptance`）および最終独立レビュー・記録照合（`T12.01.final-review`）は別段階の残差として `remaining` を維持。
- 現行 Rust 版自身の通常保存・復元・更新（`schema_version: 1`）は製品機能であり本監査で排除していない。
