# テスト結果: Web 端末・表示・接続・エージェント・通知設定の正式受入（T13.02.terminal-settings / T13.02.agent-settings）

## 実行したもの
- 対象 HEAD: `1daa8763`（`feature/native-web-settings-acceptance` 未コミット差分あり）
- `pnpm --dir web exec vitest run tests/native-notification-controller.test.ts tests/native-notification-store.test.ts tests/notification-delivery.test.ts tests/notification-history.test.ts tests/notification-summary.test.ts tests/notifications.test.ts tests/terminal-file-api.test.ts tests/terminal-file-link-controller.test.ts tests/terminal-file-links.test.ts tests/display-layout.test.ts` — 10 files / 61 passed / 0 failed / 0 skipped (2.62s)
- `python3 scripts/migration-progress.py --check --previous /tmp/progress-prev.json` — exit 0（`受入重み 56.66/67 (84.6%)、完全受入 46/67 (68.7%)、段階: 受入済み 151/225 件`）
- 固定 release バイナリー（`soda` SHA `adda83c3d5e0f68db9d706556998c6ccc638b3731bbeb88bf44257fb16a6e267`）＋実 Chromium による `node scripts/smoke_web_settings.mjs` — exit 0
  - `ok web settings smoke (theme=catppuccin-latte+buttonTheme=actions+display+notify persisted & DOM-reflected across reload, agent integrations live, PTY ok, pageErrors=0, legacy=0)`

## 受け入れ基準ごとの判定
- AC1: pass — Web 通知・表示・端末ファイル設定 Vitest 10 ファイル 61 試験が全 PASS。
- AC2: pass — 実 Chromium＋隔離 release `soda` で設定ダイアログの「テーマ」「表示」「端末」およびログイン／接続設定領域が描画され、テーマ（`catppuccin-latte`）・ボタン配色（`actions`）・表示トグルの変更がリロード後も `document.documentElement` および設定ダイアログへ復元され、実 PTY 入力できることを確認。
- AC3: pass — 同じ実 Chromium セッションで「通知」「エージェント連携」セクションが描画され、通知トグル変更がリロード後も復元され、実サーバ `agent_integrations_status` 由来の `Claude`/`Codex` 状態が表示され、`pageerror` 0 件・レガシー URL 要求 0 件を確認。
- AC4: pass — `.aidev/config.yml` へ `node scripts/smoke_web_settings.mjs` を登録し、`./scripts/aidev smoke`（9/9 本、下記参照）を通過。
- AC5: pass — `docs/migration/progress.json`（`T13.02.terminal-settings`・`T13.02.agent-settings` → `accepted`、`evidence`・`progressNote` 更新、ベースライン定義不変）・`docs/migration/progress.md`・親台帳 `.aidev/works/20261115-native-sodashitsu/tasks.md` を同期し、`python3 scripts/migration-progress.py --check --previous` を通過。

## 失敗の証跡
なし（製品コード変更なし、全試験・E2E スモーク PASS）。

## 起動確認（smoke）
`./scripts/aidev smoke`（9 本すべて pass、exit 0、所要 56s）:
```text
smoke: 20261211-native-web-settings-acceptance
$ python3 scripts/migration-progress.py --check
OK: 受入重み 56.66/67 (84.6%）、完全受入 46/67 (68.7%)。行内訳: 完全 46、部分 19、未受入 2。段階: 受入済み 151/225 件（件数は参考値。重み率の分母は行数）
$ node scripts/smoke_web_design_parity.mjs
ok embedded web design parity smoke (20 assets, 5x404, login, PTY x2, screens, settings, reload, mobile, pageErrors=0, legacy=0)
$ node scripts/smoke_web_usage_and_controls.mjs
ok web usage and controls smoke (Codex quota 12.5%/Plus rendered, 0 fabricated agent rows, SmokeGroup + 2 tabs persisted & sodactl-verified, PTY x2, pageErrors=0, legacy=0)
$ node scripts/smoke_web_settings.mjs
ok web settings smoke (theme=catppuccin-latte+buttonTheme=actions+display+notify persisted & DOM-reflected across reload, agent integrations live, PTY ok, pageErrors=0, legacy=0)
$ python3 scripts/smoke_workspace_organization.py
ok workspace organization smoke (CLI CRUD/reorder/collapse/delete/auth=3, TUI Ctrl+B U/Esc/PTY return, restart persistence)
$ python3 scripts/smoke_additional_agents.py
ok additional agents smoke (WS unauth=401, agent_sessions/conversation stale-run, sodactl agent usage, Codex quota+cache+cost, statusline-run)
$ python3 scripts/smoke_state_schema_boundary.py
ok state schema boundary smoke (session v2/unknown/corrupt fail-closed+preserved, auth v2 fail-closed+preserved, v1 recovery UUID intact)
$ python3 scripts/smoke_sodactl_command_contract.py
ok sodactl command contract smoke (exit 2 input/non-loopback, exit 3 auth/logout-revocation, exit 0 single-line JSON across login/session/8 mgmt/logout/debug)
$ SODA_TEST_FIXED_BIN_DIR="${SODA_TEST_FIXED_BIN_DIR:-$PWD/target/release}" ./scripts/smoke --graph-cli
ok graph CLI controls, server revisions, stopped pane, JSON reads, and real PTY input
smoke: pass (exit 0, 9 本)
```

## 未検証の穴（skip / 環境不足）
- 残る追加質問形式・画面間質問操作（`T13.02.extended-questions`）は別段階の残差として `remaining` を維持。
- OS ネイティブ通知権限ダイアログの実許可、実外部音声合成バイナリー実行、および利用者承認待ち候補画面（`WorkInspection` / `RegistrationEditor`）の本採用は非対象。
