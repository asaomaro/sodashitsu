# タスク分解: Web 端末・表示・接続・エージェント・通知設定の正式受入（T13.02.terminal-settings / T13.02.agent-settings）

## タスク
- [x] T1: Web 設定・通知・表示・端末ファイル Vitest 単体試験 10 ファイルの再確認
      AC: AC1
      検証: `pnpm --dir web exec vitest run tests/native-notification-controller.test.ts tests/native-notification-store.test.ts tests/notification-delivery.test.ts tests/notification-history.test.ts tests/notification-summary.test.ts tests/notifications.test.ts tests/terminal-file-api.test.ts tests/terminal-file-link-controller.test.ts tests/terminal-file-links.test.ts tests/display-layout.test.ts` の全通過を確認し `test-result.md` へ記録する。
- [x] T2: 実 Chromium E2E スモーク `scripts/smoke_web_settings.mjs` 作成・実行と `.aidev/config.yml` 登録
      AC: AC2, AC3, AC4
      検証: 隔離 `0700` 環境で固定 release `soda` と実 Chromium を起動し、(1) 設定ダイアログの「テーマ」「表示」「端末」および接続／ログイン設定描画・テーマおよび表示／端末設定変更とリロード後の DOM 反映・設定値復元・実 PTY 入力継続、(2) 「通知」「エージェント連携」描画・通知設定変更のリロード後復元・実サーバ由来エージェント状態表示、`pageerror` 0 件・レガシー URL 要求 0 件を確認し、`.aidev/config.yml` へ登録して `./scripts/aidev smoke`（9/9 本）全通過を確認する。
- [x] T3: 進捗台帳・親台帳の同期と `cross` 点検
      AC: AC5
      検証: `docs/migration/progress.json`（`T13.02.terminal-settings`・`T13.02.agent-settings` → `accepted`、`evidence`・`progressNote` 更新、ベースライン定義不変）・`docs/migration/progress.md`・親台帳 `.aidev/works/20261115-native-sodashitsu/tasks.md` を同期し、`python3 scripts/migration-progress.py --check --previous` 通過と独立 `cross` taskcheck を確認する。

## 変更箇所と検証の対応
| 変更箇所 | 壊れ得る利用操作 | 確認する試験 |
| --- | --- | --- |
| `scripts/smoke_web_settings.mjs`・`.aidev/config.yml` | Web 設定ダイアログ変更・保存・リロード復元・エージェント連携表示・全スモーク実行 | `node scripts/smoke_web_settings.mjs`、`./scripts/aidev smoke` |
| `docs/migration/progress.{json,md}`・親台帳 | 進捗集計・ベースライン定義整合 | `python3 scripts/migration-progress.py --check --previous` |
