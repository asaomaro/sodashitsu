# テスト結果: Web モバイル画面操作・キーボード／支援機能操作の正式受入（T13.04.mobile-features / T13.04.accessibility）

## 実行したもの
- 対象 HEAD: `a7d4e99e`（`feature/native-web-mobile-a11y` 未コミット差分あり）
- `pnpm --dir web exec vitest run tests/keyboard.test.ts tests/clipboard-key.test.ts tests/display-focus.test.ts` — 3 files / 11 passed / 0 failed / 0 skipped (346ms)
- `python3 scripts/migration-progress.py --check --previous /tmp/progress-prev.json` — exit 0（`受入重み 56.88/67 (84.9%)、完全受入 46/67 (68.7%)、段階: 受入済み 153/225 件`）
- 固定 release バイナリー（`soda` SHA `adda83c3d5e0f68db9d706556998c6ccc638b3731bbeb88bf44257fb16a6e267`）＋実 Chromium による `node scripts/smoke_web_mobile_and_a11y.mjs` — exit 0
  - `ok web mobile and a11y smoke (desktop ARIA/keyboard Space+Escape focus return/PTY, mobile 390x844 PanePicker/Dashboard/ExtraKeys/Graph/Settings/PTY, pageErrors=0, legacy=0)`

## 受け入れ基準ごとの判定
- AC1: pass — Web キーボード・フォーカス・クリップボードキー Vitest 3 ファイル 11 試験が全 PASS。
- AC2: pass — 実 Chromium モバイルコンテキスト（`390x844`・`hasTouch: true`・`isMobile: true`）で `.mobile-shell`・`PanePicker`・ダッシュボードダイアログ遷移＆`Escape`復帰・補助キーボード（`ExtraKeys`）・連携グラフ・設定ダイアログ開閉およびモバイル画面での実 PTY コマンド実行（`MOBILE_PTY_OK`）を確認。
- AC3: pass — 実 Chromium デスクトップコンテキストで ARIA ロール／ラベル（`tablist`/`tab`/`switch`/`dialog`/`aria-label="メニュー"`）、キーボードのみでのメニュー起動→設定ダイアログ→ダイアログ内フォーカス確認→`Space` 通知スイッチ切替→`Escape` 閉鎖後の WAI-ARIA フォーカス復帰（`sidebar-footer-menu`）→マウスクリックなしの `Tab` キー端末復帰および実 PTY コマンド実行（`A11Y_PTY_OK`）を確認し、全手順で `pageerror` 0 件・レガシー URL 要求 0 件を確認。
- AC4: pass — `.aidev/config.yml` へ `node scripts/smoke_web_mobile_and_a11y.mjs` を登録し、`./scripts/aidev smoke`（10/10 本、下記参照）を通過。
- AC5: pass — `docs/migration/progress.json`（`T13.04.mobile-features`・`T13.04.accessibility` → `accepted`、`evidence`・`progressNote` 更新、ベースライン定義不変）・`docs/migration/progress.md`・親台帳 `.aidev/works/20261115-native-sodashitsu/tasks.md` を同期し、`python3 scripts/migration-progress.py --check --previous` を通過。

## 失敗の証跡
なし（製品コード変更なし、全試験・E2E スモーク PASS）。

## 起動確認（smoke）
`./scripts/aidev smoke`（10 本すべて pass、exit 0、所要 1m12s）:
```text
smoke: 20261211-native-web-mobile-a11y
$ python3 scripts/migration-progress.py --check
OK: 受入重み 56.88/67 (84.9%）、完全受入 46/67 (68.7%)。行内訳: 完全 46、部分 19、未受入 2。段階: 受入済み 153/225 件（件数は参考値。重み率の分母は行数）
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
$ SODA_TEST_FIXED_BIN_DIR="${SODA_TEST_FIXED_BIN_DIR:-$PWD/target/release}" ./scripts/smoke --graph-cli
ok graph CLI controls, server revisions, stopped pane, JSON reads, and real PTY input
smoke: pass (exit 0, 10 本)
```

## 未検証の穴（skip / 環境不足）
- 残る CLI・デスクトップ画面連携（`T13.04.cli-desktop-integrations`）、Windows / macOS 実機（`T13.04.windows` / `T13.04.macos`）は別段階の残差として `remaining` を維持。
- 実機 iOS / Android の物理スクリーンリーダー（VoiceOver / TalkBack）および OS ソフト IME 音声読み上げ自体は Linux ヘッドレス環境では非対象。
