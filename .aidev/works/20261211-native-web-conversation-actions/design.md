# 仕様設計: 残る会話・エージェント画面操作の正式受入（T13.03.conversation-actions）

## 方針
採用済み Vue と `sodashitsu-server`・`sodactl` の間には、会話ウィンドウ（`ConversationWindow.vue`）・セッションツール（`SessionToolsWindow.vue`）・セッション切替（`SessionSwitchDialog.vue`）・サブエージェント一覧（`SubagentListDialog.vue`）・ステータスライン設定（`StatuslineSettingsDialog.vue`）・ペイン利用状況・エージェント命名（`sodactl agent rename`）が既に結線されている。本 work では原則として製品コードを追加せず（実ブラウザー試験で欠損が見つかった場合のみ最小修正と負対照を記録）、対象 Vitest 単体試験 6 ファイルと固定 release `soda`/`sodactl`＋実 Chromium E2E スモーク `scripts/smoke_web_conversation_actions.mjs` で AC1〜AC5 を検証し、進捗台帳を同期する。

## 非対象・境界
- `T13.03.remote-operations`（別機器の残るワークスペース・グラフ・予約・リモートデスクトップ表示）は `docs/migration/progress.json` 上で `remaining` のまま変更しない。
- 利用者承認待ち候補画面（`WorkInspection` / `RegistrationEditor`）は本採用しない。
- Node 初回移行・旧保存／旧認証フォールバック・レガシー互換コードは持ち込まない。

## AC ごとの検証設計

### AC1: 対象 Vitest 単体試験 6 ファイル
- `web/` で以下 6 ファイルを実行し全通過（0 failed）を確認する:
  - `web/tests/agent-conversation.test.ts`
  - `web/tests/agent-subagents.test.ts`
  - `web/tests/agent-history.test.ts`
  - `web/tests/agent-observation.test.ts`
  - `web/tests/agent-display.test.ts`
  - `web/tests/session-tools.test.ts`

### AC2: 実 PTY 前景 `claude` フック報告・`sodactl agent rename`・サブエージェント画面反映
- 隔離 `0700` 一時ディレクトリ（`umask 077`・`SODA_*`/`DISPLAY`/`WAYLAND_DISPLAY` 除去）で固定 release `target/release/soda` を `127.0.0.1:0` 起動する。
- `target/release/sodactl workspace create --shell <enter.sh>` で前景 `claude` ジョブ（`#!/bin/bash` + `set -m`、ELF コピーした `claude` バイナリー＋ドライバー）を実行する実 PTY ペインを作成する。
- ドライバーは実 PTY 内で `sodactl agent report-hook --engine claude` により `SessionStart` と `SubagentStart`（`agent_id: "child_smoke_1"`, `agent_type: "research:SmokeChild"`）を報告し、さらに `sodactl agent rename <PANE> --name smoke-agent --url <URL>` でエージェント名を設定する。
- Playwright 実 Chromium でログインし、サイドバー／ペイン画面の可視 DOM にエージェント名 `smoke-agent` とサブエージェント件数／一覧入口が現れることを条件待機で確認する（`waitForTimeout` のみに依存しない）。
- コンテキストメニューから `サブエージェントの一覧`（`SubagentListDialog`）を開き、`research:SmokeChild` 行が可視 DOM に描画されることを確認し、`Escape` で閉じる。
- その後ドライバーへ合図して `SubagentStop` を報告させ、サイドバー／`SubagentListDialog` のアクティブサブエージェント表示が更新されることを条件待機で確認する。

### AC3: 未認証拒否・コンテキストメニューダイアログ操作・フォーカス復帰・PTY エコー
- 未認証 HTTP リクエスト（`POST /api/v1/workspaces`）が HTTP `401` で拒否されることを確認する。
- 実 Chromium でペイン／サイドバーのコンテキストメニューから `Statuslineの設定…`（`StatuslineSettingsDialog`）、およびペインヘッダーの `[data-pane-action="info"]` ボタンから `利用状況` ポップオーバー（`PaneInfoPopover`）をそれぞれ開き、エラーなく可視 DOM に表示されること、`Escape` で閉鎖して非表示になり、手動 `.focus()` なしで `document.activeElement` が `.xterm`（または開き元）へ自動復帰することを条件待機で確認する。
- 前景 `claude` ドライバーを終了させて同一ペインの対話シェル（`/bin/bash`）へ戻し、ダイアログの `Escape` 閉鎖後に自動復帰した `.xterm` フォーカスからキー入力を行い、ブラウザー受信 WebSocket フレーム（`framereceived`、xterm canvas 描画の直接読取り不能のため `e2e-observe-browser.md` に基づき採用）と実行証拠ファイルで実 PTY エコーを確認する。全実行中の `pageErrors == 0`・レガシー経路リクエスト `0` 件であることを確認する。

### AC4: スモーク登録
- `.aidev/config.yml` の `smokeCommands` へ `node scripts/smoke_web_conversation_actions.mjs` を追加し、`./scripts/aidev smoke`（15/15 本）全通過を確認する。

### AC5: 進捗台帳同期
- `docs/migration/progress.json` の `T13.03.conversation-actions` のみを `status: "accepted"` へ更新（ベースライン `note`・`legacyStatus`・`weight` および `T13.03.remote-operations` は不変更、`evidence`・`progressNote` 更新）、`docs/migration/progress.md` 再生成、親台帳 `.aidev/works/20261115-native-sodashitsu/tasks.md` の `T13.03` 行更新、`python3 scripts/migration-progress.py --check --previous /tmp/progress-prev.json` 通過を確認する。

## 受け入れ基準との対応
- AC1: Vitest 6 ファイル全通過。
- AC2: `scripts/smoke_web_conversation_actions.mjs` による実 PTY 前景 `claude` の `SessionStart`/`SubagentStart`/`SubagentStop` と `sodactl agent rename`（`smoke-agent`）のサイドバー・`SubagentListDialog` 可視 DOM 反映・更新確認。
- AC3: `scripts/smoke_web_conversation_actions.mjs` による未認証 HTTP `401`、コンテキストメニューからの `SubagentListDialog`・`StatuslineSettingsDialog`・`利用状況` ダイアログ表示・`Escape` 閉鎖・フォーカス復帰・ブラウザー観測 PTY エコー、`pageErrors == 0`・レガシー 0 件確認。
- AC4: `.aidev/config.yml` 登録と `./scripts/aidev smoke`（15/15 本）全通過。
- AC5: `docs/migration/progress.{json,md}`・親台帳同期および `migration-progress.py --check --previous` 通過。
