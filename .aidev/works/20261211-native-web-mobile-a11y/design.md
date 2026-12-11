# 仕様設計: Web モバイル画面操作・キーボード／支援機能操作の正式受入（T13.04.mobile-features / T13.04.accessibility）

## 方針
採用済み Vue にはモバイル専用シェル（`MobileShell.vue`・`PanePicker.vue`・`ExtraKeys.vue`）および ARIA ロール／キーボード操作・モーダルフォーカス復帰（`SettingsDialog.vue`・`TabBar.vue`・`Sidebar.vue`）が組込み release `soda` に結線されている。本 work では製品コードを追加せず、既存 Vitest 契約単体試験と実 Chromium＋隔離 release `soda` による E2E スモーク `scripts/smoke_web_mobile_and_a11y.mjs` で AC1〜AC5 を検証し、進捗台帳を同期する。

## AC ごとの検証設計

### AC1: キーボード・フォーカス・クリップボードキー Vitest 単体試験
- `pnpm --dir web exec vitest run tests/keyboard.test.ts tests/clipboard-key.test.ts tests/display-focus.test.ts` を実行し全通過を確認する。

### AC2: モバイル画面・タッチ・ソフト補助キー・追加画面 E2E（`scripts/smoke_web_mobile_and_a11y.mjs`）
- 隔離 `0700` 一時ディレクトリ（`HOME`・`XDG_*`・`SODA_STATE`、`SODA_*` / `DISPLAY` / `WAYLAND_DISPLAY` 除去）で固定 release `target/release/soda` を起動し、先にデスクトップ UI（AC3）でワークスペース／稼働 PTY を作成したうえで、モバイルコンテキスト（`viewport: { width: 390, height: 844 }`, `hasTouch: true`, `isMobile: true`）でログインして同一稼働ペインへ接続する。
- `.mobile-shell` の描画を確認し、以下を連続操作する:
  1. `.mobile-shell-title` タップで `PanePicker`（`[role="dialog"][aria-modal="true"][aria-label="pane の一覧"]`）が開くことを確認し、「ダッシュボード（利用状況の一覧）」を選んでダッシュボード遷移を確認後、端末画面（`.mobile-shell`）へ戻る。
  2. `.mobile-shell-keyboard-btn[aria-label="キーボード"]` タップで補助キーボード（`ExtraKeys`）が表示されることを確認し、再度タップで閉じる。
  3. `.mobile-shell-graph-btn` で連携グラフ画面を開き、端末へ戻る。
  4. `.mobile-shell-settings-btn` で設定ダイアログ（`dialog[open][aria-labelledby="settings-title"]`）を開き、`Escape` で閉じる。
  5. モバイル画面上の実 PTY（`.xterm-screen`）へコマンドを入力し、出力ファイル生成を確認する。

### AC3: デスクトップ・キーボード／支援機能・フォーカス復帰 E2E（`scripts/smoke_web_mobile_and_a11y.mjs`）
- 同じ起動中 `soda` に対し、デスクトップコンテキスト（`viewport: { width: 1280, height: 900 }`）でログインする。
- 主要 ARIA ロール／ラベル（`[role="tablist"]`・`[role="tab"]`・`button[data-sidebar-act="menu"][aria-label="メニュー"]`）の存在を確認する。
- キーボード操作のみで:
  1. `button[data-sidebar-act="menu"]` へフォーカスして `Enter` でメニューを開き、「設定」項目を `Enter` で起動し、`dialog[open][aria-labelledby="settings-title"]` が開くこと、およびダイアログ内にフォーカスが移ることを確認する。
  2. ダイアログ内の通知スイッチ（`section[aria-labelledby="settings-notify"] button[role="switch"]`）へフォーカスして `Space` キーで `aria-checked` が反転することを確認する。
  3. `Escape` キーでダイアログを閉じた後、マウスクリックや人為的な `.focus()` を行わず直接 `document.activeElement` のフォーカス復帰を確認し、そのままキーボード入力で実 PTY コマンドを実行して出力ファイル生成を確認する（フォーカスが端末以外へ戻る設計の場合は端末へ移るキーボード操作のみで行い、マウスクリックを使わない）。
- モバイル・デスクトップ全手順を通じて `pageerror` 0 件・レガシー URL 要求 0 件を確認する。

### AC4: スモーク登録
- `.aidev/config.yml` の `smokeCommands` へ `node scripts/smoke_web_mobile_and_a11y.mjs` を追加し、`./scripts/aidev smoke`（10/10 本）全通過を確認する。

### AC5: 進捗台帳同期
- `docs/migration/progress.json` の `T13.04.mobile-features` および `T13.04.accessibility` を `status: "accepted"` へ更新（ベースライン `note`・`legacyStatus`・`weight` 不変更、`evidence`・`progressNote` 更新）、`docs/migration/progress.md` 再生成、親台帳 `.aidev/works/20261115-native-sodashitsu/tasks.md` の `T13.04` 行更新、`python3 scripts/migration-progress.py --check --previous` 通過を確認する。

## 受け入れ基準との対応
- AC1: Web キーボード・フォーカス・クリップボードキー Vitest 3 ファイルの全通過。
- AC2: `scripts/smoke_web_mobile_and_a11y.mjs` によるモバイルコンテキスト（`390x844`/`hasTouch`/`isMobile`）での `.mobile-shell`・`PanePicker`・ダッシュボード遷移＆復帰・`ExtraKeys`・連携グラフ・設定ダイアログ・実 PTY 入力確認。
- AC3: `scripts/smoke_web_mobile_and_a11y.mjs` によるデスクトップコンテキストでの ARIA ロール／ラベル・キーボード連続操作（メニュー→設定→`Space` スイッチ切替→`Escape` 閉鎖→実 PTY 入力復帰）・`pageerror=0`・`legacyRequests=0` 確認。
- AC4: `.aidev/config.yml` 登録と `./scripts/aidev smoke`（10/10 本）全通過。
- AC5: `docs/migration/progress.{json,md}`・親台帳同期および `migration-progress.py --check --previous` 通過。
