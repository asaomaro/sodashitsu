# タスク分解: 残る会話・エージェント画面操作の正式受入（T13.03.conversation-actions）

## タスク
- [x] T1: 対象 Vitest 単体試験 6 ファイルの再確認
      AC: AC1
      検証: `web/` で `npx vitest run tests/agent-conversation.test.ts tests/agent-subagents.test.ts tests/agent-history.test.ts tests/agent-observation.test.ts tests/agent-display.test.ts tests/session-tools.test.ts` を実行し、全通過（0 failed）を `test-result.md` へ記録する。
- [x] T2: 実 Chromium E2E スモーク `scripts/smoke_web_conversation_actions.mjs` 作成・単独実行と `.aidev/config.yml` 登録
      AC: AC2, AC3, AC4
      検証: `node scripts/smoke_web_conversation_actions.mjs` を単独実行し、隔離 `0700` 環境の固定 release `soda`/`sodactl`＋実 Chromium で (1) 未認証 HTTP `401` 拒否、(2) 実 PTY 前景 `claude` の `SessionStart`/`SubagentStart`/`SubagentStop` 報告および `sodactl agent rename <PANE> --name smoke-agent` のサイドバー／`SubagentListDialog` 可視 DOM 反映・更新、(3) ペイン入口からの `SubagentListDialog`・`StatuslineSettingsDialog`・`利用状況` ポップオーバー表示、`Escape` 閉鎖後の手動 `.focus()` なしフォーカス自動復帰、同一ペイン `/bin/bash` 復帰後のブラウザー観測 PTY エコー（`framereceived`＋実行証拠）、`pageErrors == 0`・レガシー経路 `0` 件を確認したうえで `.aidev/config.yml` へ登録する（全体の `./scripts/aidev smoke` 15/15 本は T3 の台帳同期後の `test` 工程で 1 回のみ正式実行する）。
- [x] T3: 進捗台帳・親台帳の同期と独立 `cross` 点検
      AC: AC5
      検証: `docs/migration/progress.json`（`T13.03.conversation-actions` のみ `accepted`、`evidence`・`progressNote` 更新、ベースライン定義および `T13.03.remote-operations` 不変）・`docs/migration/progress.md`・親台帳 `.aidev/works/20261115-native-sodashitsu/tasks.md` を同期し、`python3 scripts/migration-progress.py --check --previous /tmp/progress-prev.json` 通過と独立 `cross` 点検を確認する。

## 変更箇所と検証の対応
| 変更箇所 | 壊れ得る利用操作 | 確認する試験 |
| --- | --- | --- |
| `scripts/smoke_web_conversation_actions.mjs`・`.aidev/config.yml` | エージェント命名・サブエージェント一覧／更新・ステータスライン／利用状況ダイアログ・フォーカス復帰・全スモーク | `node scripts/smoke_web_conversation_actions.mjs`、`./scripts/aidev smoke` |
| `docs/migration/progress.{json,md}`・親台帳 | 進捗集計・ベースライン定義整合 | `python3 scripts/migration-progress.py --check --previous /tmp/progress-prev.json` |
