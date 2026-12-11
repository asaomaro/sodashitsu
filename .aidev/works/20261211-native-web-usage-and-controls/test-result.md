# テスト結果: Web ダッシュボード利用状況・アカウント枠と作業先／タブ／グループ画面管理の正式受入（T13.03.usage / T13.03.other-controls）

## 実行したもの
- 対象 HEAD: `aaa00736`（`feature/native-web-usage-and-controls` 未コミット差分あり）
- `pnpm --dir web exec vitest run tests/agent-usage.test.ts tests/agent-usage-accounts.test.ts tests/child-usage.test.ts tests/usage-insights-providers.test.ts tests/workspace-organization.test.ts tests/organization-items.test.ts` — 6 files / 22 passed / 0 failed / 0 skipped (303ms)
- `python3 scripts/migration-progress.py --check --previous /tmp/progress-prev.json` — exit 0（`受入重み 56.37/67 (84.1%)、完全受入 46/67 (68.7%)、段階: 受入済み 149/225 件`）
- 固定 release バイナリー（`soda` SHA `adda83c3d5e0f68db9d706556998c6ccc638b3731bbeb88bf44257fb16a6e267`、`sodactl` SHA `24f2a31a3b873f2fcc7f88c12be7ac6eaa13103238bfadec4de97b36f5c3a375`）＋実 Chromium による `node scripts/smoke_web_usage_and_controls.mjs` — exit 0
  - `ok web usage and controls smoke (Codex quota 12.5%/Plus rendered, 0 fabricated agent rows, SmokeGroup + 2 tabs persisted & sodactl-verified, PTY x2, pageErrors=0, legacy=0)`

## 受け入れ基準ごとの判定
- AC1: pass — Web 利用状況・アカウント枠・ワークスペース整理 Vitest 6 ファイル 22 試験が全 PASS。
- AC2: pass — 実 Chromium＋隔離 release `soda` で「状況」（ダッシュボード）画面に隔離 `CODEX_HOME` フィクスチャ由来の `Codex`・使用率（`12.5%`/`13%`）・プラン（`Plus`）がいずれも描画され、非エージェントペインの偽行 0 件・`pageerror` 0 件・レガシー URL 要求 0 件であり、端末復帰後に実 PTY 出力ファイル生成を確認。
- AC3: pass — 同じ実 Chromium セッションでワークスペース作成・手動グループ `SmokeGroup` 作成・新規タブ追加＆切替・リロード後復元を実行し、サーバ側 `sodactl workspace organize list` および `sodactl state` の `snapshot.{workspaces,groups}` と一致し、リロード後も実 PTY 入力できることを確認。
- AC4: pass — `.aidev/config.yml` へ `node scripts/smoke_web_usage_and_controls.mjs` を登録し、`./scripts/aidev smoke`（8/8 本、下記参照）を通過。
- AC5: pass — `docs/migration/progress.json`（`T13.03.usage`・`T13.03.other-controls` → `accepted`）・`docs/migration/progress.md`・親台帳 `.aidev/works/20261115-native-sodashitsu/tasks.md` を同期し、`python3 scripts/migration-progress.py --check --previous` を通過。

## 失敗の証跡
なし（製品コード変更なし、全試験・E2E スモーク PASS）。

## 起動確認（smoke）
`./scripts/aidev smoke`（8 本すべて pass、exit 0、所要 42s）:
```text
smoke: 20261211-native-web-usage-and-controls
$ python3 scripts/migration-progress.py --check
OK: 受入重み 56.37/67 (84.1%）、完全受入 46/67 (68.7%)。行内訳: 完全 46、部分 19、未受入 2。段階: 受入済み 149/225 件（件数は参考値。重み率の分母は行数）
$ node scripts/smoke_web_design_parity.mjs
ok embedded web design parity smoke (20 assets, 5x404, login, PTY x2, screens, settings, reload, mobile, pageErrors=0, legacy=0)
$ node scripts/smoke_web_usage_and_controls.mjs
ok web usage and controls smoke (Codex quota 12.5%/Plus rendered, 0 fabricated agent rows, SmokeGroup + 2 tabs persisted & sodactl-verified, PTY x2, pageErrors=0, legacy=0)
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
smoke: pass (exit 0, 8 本)
```

## 未検証の穴（skip / 環境不足）
- 遠隔 SSH 機器の残る管理導線・リモートデスクトップ表示（`T13.03.remote-operations`）および残る会話・エージェント画面操作（`T13.03.conversation-actions`）は別段階の残差として `remaining` を維持。
- 固定 TS 版に存在しない任意 work binding GUI の新設、および利用者承認待ち候補画面（`WorkInspection` / `RegistrationEditor`）の本採用は非対象。
