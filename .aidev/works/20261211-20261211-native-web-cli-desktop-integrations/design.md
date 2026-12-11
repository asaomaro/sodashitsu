# 仕様設計: 残る CLI・デスクトップとの画面連携の正式受入（T13.04.cli-desktop-integrations）

## 方針
採用済み Vue 画面と `sodactl`・`sodashitsu-server` の間には、ペイン内質問＋成果物（`sodactl ask` ↔ `question-screen.ts` / `question-artifact-frame.ts`）、ペイン内 display（`sodactl display set|close` ↔ `DisplaySurface.vue` / `DisplayFrame.vue` / `display-focus.ts`）、拡張管理（`extensions.ts`）・設定／音声通知入口（`SettingsDialog.vue`）・終了時フォーカス復帰が既に結線されている。本 work では原則として製品コードを追加せず（実ブラウザー試験で欠損が見つかった場合のみ最小修正と負対照を記録）、対象 Vitest 単体試験 8 ファイルと固定 release `soda`/`sodactl`＋実 Chromium E2E スモーク `scripts/smoke_web_cli_desktop_integrations.mjs` で AC1〜AC5 を検証し、進捗台帳を同期する。

## 非対象・境界
- `T13.04.windows`・`T13.04.macos` は別段階として `docs/migration/progress.json` で `remaining` のまま変更しない。
- 利用者承認待ち候補画面（`WorkInspection` / `RegistrationEditor`）は本採用しない。
- ネイティブ Python 音声合成ランタイム自体は既受入（T10.04）であり、本 work では Vue 側の音声・通知音設定入口（`SettingsDialog.vue` の通知音設定）と画面連携を検証する。
- Node 初回移行・旧保存／旧認証フォールバック・レガシー互換コードは持ち込まない。

## AC ごとの検証設計

### AC1: 対象 Vitest 単体試験 8 ファイル
- `web/` で以下 8 ファイルを実行し全通過（0 failed）を確認する:
  - `web/tests/pane-questions.test.ts`
  - `web/tests/question-screen.test.ts`
  - `web/tests/question-artifact-frame.test.ts`
  - `web/tests/display-client.test.ts`
  - `web/tests/display-focus.test.ts`
  - `web/tests/displays.test.ts`
  - `web/tests/extensions.test.ts`
  - `web/tests/extension-packages.test.ts`

### AC2: `sodactl ask`（成果物／コード付き質問）のブラウザー表示・回答返却・フォーカス復帰
- 隔離 `0700` 一時ディレクトリ（`umask 077`・`SODA_*`/`DISPLAY`/`WAYLAND_DISPLAY` 除去）で固定 release `target/release/soda` を `127.0.0.1:0` 起動し、Playwright 実 Chromium でログインして実 PTY ワークスペースを作成する。
- 実 PTY ペイン内から `target/release/sodactl ask --timeout 15000` へコード／成果物ブロックおよび複数設問（必須テキスト＋選択）を含む JSON を stdin で渡して起動する。
- ブラウザー上で質問ダイアログ（`page.getByRole('dialog', { name: 'ペインからの質問' })` または `dialog[open]`、および Shadow DOM / 可視要素内の設問タイトル・コード／成果物コンテンツ）が描画されることを条件待機で確認する（`waitForTimeout` のみに依存しない）。
- ブラウザーから回答を入力・選択して送信し、`sodactl ask` プロセスが終了コード `0` で完了して標準出力の回答 JSON に送信値が含まれること、ダイアログが閉鎖されること、`document.activeElement` による端末／画面フォーカス復帰とブラウザー側で観測する実 PTY エコー（xterm DOM バッファまたはブラウザー受信フレーム＋端末表示）を確認する。

### AC3: 未認証拒否・`sodactl display` 連携・設定／音声／拡張入口と終了時フォーカス復帰
- 未認証 HTTP リクエスト（`/api/v1/workspaces`）が HTTP `401` で拒否されることを確認する。
- 実 PTY ペイン内から `target/release/sodactl display set smoke-panel --kind panel --format markdown --title "Smoke Panel" --text "CLI Display Body"` を実行し、実 Chromium の可視 DOM に `Smoke Panel` と `CLI Display Body` が描画されることを条件待機で確認する。
- `target/release/sodactl display close smoke-panel` で display パネルを閉じ、可視 DOM から消えること、`document.activeElement` が端末側へ復帰すること、およびブラウザー側で観測する実 PTY エコー（xterm DOM / ブラウザー受信フレーム）が継続することを確認する。
- 設定ダイアログ（`dialog[open][aria-labelledby="settings-title"]`）を開き、通知・音声（通知音設定入口）・表示・端末・エージェント連携の各セクションおよび利用可能な拡張・表示設定入口が現行 API へエラーなく接続されていること（レガシー経路リクエスト `0` 件）、`Escape` で閉鎖した後に `document.activeElement` が開き元／端末へ復帰しブラウザー観測の実 PTY エコーが通ること、および全実行中の `pageErrors == 0` を確認する。

### AC4: スモーク登録
- `.aidev/config.yml` の `smokeCommands` へ `node scripts/smoke_web_cli_desktop_integrations.mjs` を追加し、`./scripts/aidev smoke`（13/13 本）全通過を確認する。

### AC5: 進捗台帳同期
- `docs/migration/progress.json` の `T13.04.cli-desktop-integrations` のみを `status: "accepted"` へ更新（`T13.04.windows`/`T13.04.macos` やベースライン `note`・`legacyStatus`・`weight` は不変更、`evidence`・`progressNote` 更新）、`docs/migration/progress.md` 再生成、親台帳 `.aidev/works/20261115-native-sodashitsu/tasks.md` の `T13.04` 行更新、`python3 scripts/migration-progress.py --check --previous /tmp/progress-prev.json` 通過を確認する。

## 受け入れ基準との対応
- AC1: Vitest 8 ファイル全通過。
- AC2: `scripts/smoke_web_cli_desktop_integrations.mjs` による `sodactl ask`（成果物／コード付き質問）の可視 DOM 表示・回答返却・`document.activeElement` フォーカス復帰・ブラウザー観測の実 PTY エコー確認。
- AC3: `scripts/smoke_web_cli_desktop_integrations.mjs` による未認証 HTTP `401`、`sodactl display set|close` の可視 DOM 描画／閉鎖・`document.activeElement` フォーカス復帰・実 PTY エコー、設定・音声（通知音設定）・拡張入口の現行 API 表示と `Escape` フォーカス復帰、`pageErrors == 0`・レガシー 0 件確認。
- AC4: `.aidev/config.yml` 登録と `./scripts/aidev smoke`（13/13 本）全通過。
- AC5: `docs/migration/progress.{json,md}`・親台帳同期および `migration-progress.py --check --previous` 通過。
