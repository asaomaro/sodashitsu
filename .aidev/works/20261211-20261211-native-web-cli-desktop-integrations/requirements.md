# 要件定義: 残る CLI・デスクトップとの画面連携の正式受入（T13.04.cli-desktop-integrations）

## 目的
`docs/migration/progress.json` の未受入段階 `T13.04.cli-desktop-integrations`（残る CLI・デスクトップとの画面連携を使う: 成果物、追加質問、設定・音声・拡張等の入口と終了時フォーカス）について、既存の採用済み Vue 画面・`sodactl`・Rust サーバーの結線および終了時フォーカス復帰を、対象 Vitest 単体試験群と固定 release バイナリー＋実 Chromium による E2E スモーク `scripts/smoke_web_cli_desktop_integrations.mjs` で検証し正式受入する。

## スコープ
- 対象:
  1. 既存 Vitest 単体試験群（質問・成果物フレーム・display クライアント／フォーカス・拡張管理）の再確認:
     `web/tests/pane-questions.test.ts`、`web/tests/question-screen.test.ts`、`web/tests/question-artifact-frame.test.ts`、`web/tests/display-client.test.ts`、`web/tests/display-focus.test.ts`、`web/tests/displays.test.ts`、`web/tests/extensions.test.ts`、`web/tests/extension-packages.test.ts`。
  2. 隔離環境（`0700`・`umask 077`・`SODA_*` 除去）の固定 release `target/release/soda`・`target/release/sodactl` と実 Chromium による E2E スモーク `scripts/smoke_web_cli_desktop_integrations.mjs` の作成と `.aidev/config.yml` `smokeCommands` 登録:
     - **追加質問＋成果物（`sodactl ask`）**: 実 PTY ペイン内から `sodactl ask` でコード・成果物付き質問（選択＋条件分岐または複数設問）を発行し、実 Chromium 上の Vue 質問画面に設問・成果物／選択肢が表示されること、ブラウザーから回答送信すると `sodactl ask` が終了コード 0 で回答 JSON を標準出力へ返し、質問画面閉鎖後に端末へフォーカスが戻って実 PTY 入力が通ること。
     - **ペイン内 display 連携（`sodactl display`）**: 実 PTY ペイン内から `sodactl display set` でパネルを作成・表示し、実 Chromium 上の Vue display 面にタイトル・本文が描画されること、`sodactl display close`（または画面閉鎖）で display が閉じ、端末へフォーカスが戻って実 PTY 入力が通ること。
     - **設定・音声・拡張入口と終了時フォーカス**: 実 Chromium で設定ダイアログを開き、拡張一覧／音声・表示設定入口が現行 API へ接続されエラーなく表示されること、`Escape` で閉鎖した際にフォーカスが開き元／端末へ復帰し実 PTY 入力が継続できること。
     - **健全性・境界**: `pageErrors == 0`、レガシー経路リクエスト `0` 件、未認証アクセス拒否。
  3. `docs/migration/progress.json`（`T13.04.cli-desktop-integrations` → `accepted`、`evidence`・`progressNote` 更新、ベースライン定義不変）・`docs/migration/progress.md`・親台帳 `.aidev/works/20261115-native-sodashitsu/tasks.md` の同期。
- 非対象（残差として明記）:
  - Windows / macOS 実機の画面連携（`T13.04.windows`・`T13.04.macos`）は別段階として `remaining` を維持する。
  - 利用者承認待ち候補画面（`WorkInspection` / `RegistrationEditor`）は本採用しない。
  - Node 初回移行・旧互換コードは持ち込まない。

## 受け入れ基準
- [x] AC1: 対象 Vitest 単体試験 8 ファイル（質問・成果物・display・フォーカス・拡張）が全通過している。
- [x] AC2: 実 Chromium＋固定 release `soda`/`sodactl`＋実 PTY の `scripts/smoke_web_cli_desktop_integrations.mjs` で、`sodactl ask`（成果物／コード付き質問）の可視 DOM 表示・ブラウザーからの回答返却・閉鎖後の `document.activeElement` によるフォーカス復帰およびブラウザー上で観測する実 PTY エコーを確認できる（`waitForTimeout` のみに依存せず DOM/応答条件で待機する）。
- [x] AC3: `scripts/smoke_web_cli_desktop_integrations.mjs` で、未認証アクセスの HTTP `401` 拒否、`sodactl display set` の実 Chromium 可視 DOM 描画・`close` 閉鎖・フォーカス復帰とブラウザー観測の実 PTY エコー、および設定・音声・拡張入口の現行 API 表示・`Escape` 閉鎖後フォーカス復帰（`pageErrors == 0`・レガシー経路 `0` 件）を確認できる。
- [x] AC4: `scripts/smoke_web_cli_desktop_integrations.mjs` を `.aidev/config.yml` `smokeCommands` に登録し、`./scripts/aidev smoke`（13/13 本）が全通過する。
- [x] AC5: `docs/migration/progress.json`（`T13.04.cli-desktop-integrations` → `accepted`、`evidence`・`progressNote` 更新、ベースライン定義不変）・`docs/migration/progress.md`・親台帳 `.aidev/works/20261115-native-sodashitsu/tasks.md` を同期し、`python3 scripts/migration-progress.py --check --previous <前回progress.json>` を通過する。
