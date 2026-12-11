# 要件定義: 残る会話・エージェント画面操作の正式受入（T13.03.conversation-actions）

## 目的
`docs/migration/progress.json` の未受入段階 `T13.03.conversation-actions`（残る会話・エージェント画面操作を使う: 別機器や他エンジンと、再開・要約・分岐以外の必須導線）について、採用済み Vue の会話・セッションツール・履歴・サブエージェント・エージェント表示および画面操作導線を、対象 Vitest 単体試験 6 ファイル（`ConversationWindow`・`SessionToolsWindow`・`SessionSwitchDialog`・サブエージェント・観測・表示の契約検証）と、固定 release `soda`/`sodactl`＋実 Chromium E2E スモーク `scripts/smoke_web_conversation_actions.mjs`（実 PTY 前景 `claude` のフック報告・`sodactl agent rename` 反映・`SubagentListDialog`・`StatuslineSettingsDialog`・ペイン利用状況表示・フォーカス復帰）で検証し正式受入する。

## スコープ
- 対象:
  1. 対象 Vitest 単体試験 6 ファイル（会話ウィンドウ・サブエージェント・履歴・観測・表示・セッションツール）の再確認:
     `web/tests/agent-conversation.test.ts`、`web/tests/agent-subagents.test.ts`、`web/tests/agent-history.test.ts`、`web/tests/agent-observation.test.ts`、`web/tests/agent-display.test.ts`、`web/tests/session-tools.test.ts`。
  2. 隔離環境（`0700`・`umask 077`・`SODA_*`/`DISPLAY`/`WAYLAND_DISPLAY` 除去）の固定 release `target/release/soda`・`target/release/sodactl` と実 Chromium による E2E スモーク `scripts/smoke_web_conversation_actions.mjs` の作成と `.aidev/config.yml` `smokeCommands` 登録:
     - **未認証拒否**: 未認証 HTTP リクエスト（`POST /api/v1/workspaces`）が HTTP `401` で拒否されること。
     - **実 PTY からのエージェント開始・命名・サブエージェント報告の画面反映**:
       - 実 PTY ペイン上で前景 `claude` ジョブ（`#!/bin/bash` + `set -m`）を起動し、`sodactl agent report-hook --engine claude` で `SessionStart` と `SubagentStart`（`agent_id`・`agent_type` 付き）を報告し、`sodactl agent rename <PANE> --name smoke-agent` でエージェント名を設定する。
       - 実 Chromium のサイドバー／ペイン画面にエージェント名（`smoke-agent`）と稼働中サブエージェント表示が反映されることを条件待機で確認する（`waitForTimeout` のみに依存しない）。
     - **コンテキストメニューからのダイアログ操作（`SubagentListDialog`・`StatuslineSettingsDialog`・ペイン利用状況）とフォーカス復帰**:
       - ペインのコンテキストメニューから `サブエージェントの一覧`（`SubagentListDialog`）を開き、報告されたサブエージェント行（`agent_type`）が可視 DOM に表示されること、`Escape` で閉鎖してフォーカスが復帰すること。
       - コンテキストメニューから `Statuslineの設定…`（`StatuslineSettingsDialog`）と `利用状況…` ダイアログをそれぞれ開き、現行 API へ接続されエラーなく表示されること、`Escape` で閉鎖して `.xterm` へフォーカス復帰しブラウザー側で観測する実 PTY エコー（WebSocket `framereceived`＋実行証拠）が通ること。
       - `SubagentStop` 報告後にアクティブサブエージェント表示が更新されること、`pageErrors == 0`、レガシー経路リクエスト `0` 件であること。
  3. `docs/migration/progress.json`（`T13.03.conversation-actions` → `accepted`、`evidence`・`progressNote` 更新、ベースライン定義および `T13.03.remote-operations` 不変）・`docs/migration/progress.md`・親台帳 `.aidev/works/20261115-native-sodashitsu/tasks.md` の同期。
- 非対象（残差として明記）:
  - `T13.03.remote-operations`（別機器の残るワークスペース・グラフ・予約・リモートデスクトップ表示）は別段階として `remaining` を維持する。
  - 利用者承認待ち候補画面（`WorkInspection` / `RegistrationEditor`）は本採用しない。
  - Node 初回移行・旧互換コードは持ち込まない。

## 受け入れ基準
- [x] AC1: 対象 Vitest 単体試験 6 ファイル（会話・サブエージェント・履歴・観測・表示・セッションツール）が全通過している。
- [x] AC2: 隔離 release `soda`/`sodactl`＋実 Chromium（`scripts/smoke_web_conversation_actions.mjs`）で、実 PTY 前景 `claude` の `SessionStart`/`SubagentStart`/`SubagentStop` 報告および `sodactl agent rename`（`smoke-agent`）がサイドバーおよび `SubagentListDialog` の可視 DOM に反映・更新されることを条件待機で確認できる。
- [x] AC3: `scripts/smoke_web_conversation_actions.mjs` で、未認証 HTTP `401` 拒否、ペインコンテキストメニューからの `SubagentListDialog`・`StatuslineSettingsDialog`・`利用状況` ダイアログの表示および `Escape` 閉鎖後フォーカス復帰・ブラウザー観測の実 PTY エコー（`framereceived`＋実行証拠）、および `pageErrors == 0`・レガシー経路 `0` 件を確認できる。
- [x] AC4: `scripts/smoke_web_conversation_actions.mjs` を `.aidev/config.yml` `smokeCommands` に登録し、`./scripts/aidev smoke`（15/15 本）が全通過する。
- [x] AC5: `docs/migration/progress.json`（`T13.03.conversation-actions` → `accepted`、`evidence`・`progressNote` 更新、ベースライン定義および `T13.03.remote-operations` 不変）・`docs/migration/progress.md`・親台帳 `.aidev/works/20261115-native-sodashitsu/tasks.md` を同期し、`python3 scripts/migration-progress.py --check --previous <前回progress.json>` を通過する。
