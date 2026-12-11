# タスク分解: 残る CLI・デスクトップとの画面連携の正式受入（T13.04.cli-desktop-integrations）

## タスク
- [x] T1: 対象 Vitest 単体試験 8 ファイルの再確認
      AC: AC1
      検証: `web/` で `npx vitest run tests/pane-questions.test.ts tests/question-screen.test.ts tests/question-artifact-frame.test.ts tests/display-client.test.ts tests/display-focus.test.ts tests/displays.test.ts tests/extensions.test.ts tests/extension-packages.test.ts` を実行し、全通過（0 failed）を `test-result.md` へ記録する。
- [x] T2: 実 Chromium E2E スモーク `scripts/smoke_web_cli_desktop_integrations.mjs` 作成・実行と `.aidev/config.yml` 登録
      AC: AC2, AC3, AC4
      検証: `node scripts/smoke_web_cli_desktop_integrations.mjs` を単独実行し、隔離 `0700` 環境の固定 release `soda`/`sodactl`＋実 Chromium で (1) 未認証 HTTP `401` 拒否、(2) 実 PTY 内 `sodactl ask`（コード／成果物付き質問）の可視 DOM 表示・ブラウザー回答返却・`document.activeElement` フォーカス復帰・ブラウザー観測の実 PTY エコー、(3) 実 PTY 内 `sodactl display set|close` の可視 DOM 描画／閉鎖・フォーカス復帰・実 PTY エコー、(4) 設定・音声（通知音設定）・拡張入口の現行 API 表示・`Escape` フォーカス復帰・`pageErrors == 0`・レガシー経路 `0` 件を確認したうえで `.aidev/config.yml` へ登録する（全体の `./scripts/aidev smoke` 13/13 本は T3 の台帳同期後の `test` 工程で 1 回のみ正式実行する）。
- [x] T3: 進捗台帳・親台帳の同期と `cross` 点検
      AC: AC5
      検証: `docs/migration/progress.json`（`T13.04.cli-desktop-integrations` のみ `accepted`、`evidence`・`progressNote` 更新、ベースライン定義および `T13.04.windows`/`T13.04.macos` 不変）・`docs/migration/progress.md`・親台帳 `.aidev/works/20261115-native-sodashitsu/tasks.md` を同期し、`python3 scripts/migration-progress.py --check --previous /tmp/progress-prev.json` 通過と独立 `cross` 点検を確認する。

## 変更箇所と検証の対応
| 変更箇所 | 壊れ得る利用操作 | 確認する試験 |
| --- | --- | --- |
| `scripts/smoke_web_cli_desktop_integrations.mjs`・`.aidev/config.yml` | 質問・成果物・display・設定／音声／拡張入口・フォーカス復帰・全スモーク | `node scripts/smoke_web_cli_desktop_integrations.mjs`、`./scripts/aidev smoke` |
| `docs/migration/progress.{json,md}`・親台帳 | 進捗集計・ベースライン定義整合 | `python3 scripts/migration-progress.py --check --previous /tmp/progress-prev.json` |
