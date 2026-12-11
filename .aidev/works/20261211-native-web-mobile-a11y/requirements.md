# 要件定義: Web モバイル画面操作・キーボード／支援機能操作の正式受入（T13.04.mobile-features / T13.04.accessibility）

## 目的
`docs/migration/progress.json` の未受入段階 `T13.04.mobile-features`（全機能を実モバイル画面と入力で使う）および `T13.04.accessibility`（全機能をキーボード・支援機能で使う）について、採用済み Vue（`MobileShell.vue` / `PanePicker.vue` / `ExtraKeys.vue` / `SettingsDialog.vue` ほか、組込み release `soda` 配信）の契約単体試験と実 Chromium ブラウザ E2E スモークで検証し正式受入する。

## スコープ
- 対象:
  1. Web キーボード・フォーカス・クリップボードキー関連の Vitest 契約単体試験（`tests/keyboard.test.ts`・`tests/clipboard-key.test.ts`・`tests/display-focus.test.ts`）の再確認。
  2. 固定 release バイナリー（`target/release/soda`・`target/release/sodactl`）＋実 Chromium（Playwright）による隔離 E2E スモーク `scripts/smoke_web_mobile_and_a11y.mjs` の作成と `.aidev/config.yml` `smokeCommands` 登録（`.aidev/conventions/e2e-observe-browser.md` 準拠: 実ブラウザ・`pageerror` 0・レガシー URL 要求 0）:
     - **実モバイル画面・タッチ・ソフト補助キー・追加画面（`T13.04.mobile-features`）**: モバイルコンテキスト（`390x844`・`hasTouch: true`・`isMobile: true`）でログインし、`.mobile-shell` 描画、`PanePicker`（`role="dialog" aria-modal="true"`）開閉・ダッシュボード遷移・端末復帰、`ExtraKeys`（`aria-label="キーボード"`）トグル、連携グラフ画面・設定ダイアログの開閉、およびモバイル端末での実 PTY 入力（コマンド実行→出力ファイル生成）を確認する。
     - **キーボード・支援機能・フォーカス復帰（`T13.04.accessibility`）**: デスクトップコンテキスト（`1280x900`）で ARIA ランドマーク・ロール（`role="tablist"`・`role="tab"`・`role="switch"`・`aria-label`・モーダル `dialog[open][aria-labelledby]`）を確認し、キーボード操作（フォーカス移動・`Enter`／`Space` での設定ダイアログ開閉およびスイッチ切替・`Escape` 閉鎖）の連続操作と、モーダル閉鎖後に実 PTY へそのままキーボード入力できることを確認する。
  3. `docs/migration/progress.json`（`T13.04.mobile-features`・`T13.04.accessibility` → `accepted`、`evidence`・`progressNote` 更新、ベースライン定義不変）・`docs/migration/progress.md`・親台帳 `.aidev/works/20261115-native-sodashitsu/tasks.md` の同期。
- 非対象（残差として明記）:
  - 残る CLI・デスクトップ画面連携（`T13.04.cli-desktop-integrations`）、および Windows / macOS 実機（`T13.04.windows` / `T13.04.macos`）は別段階として `remaining` を維持する。
  - 実機 iOS / Android の物理スクリーンリーダー（VoiceOver / TalkBack）および OS ソフト IME 音声読み上げ自体は Linux ヘッドレス環境では非対象（残差として明記）。

## 受け入れ基準
- [ ] AC1: Web キーボード・フォーカス・クリップボードキー関連の Vitest 契約単体試験（`tests/keyboard.test.ts`・`tests/clipboard-key.test.ts`・`tests/display-focus.test.ts`）が全通過している。
- [ ] AC2: 隔離 release `soda` ＋実 Chromium モバイルコンテキスト（`390x844`・`hasTouch: true`・`isMobile: true`）で、`.mobile-shell`・`PanePicker`・ダッシュボード遷移＆端末復帰・補助キーボード（`aria-label="キーボード"`）・連携グラフ・設定ダイアログ開閉およびモバイル画面での実 PTY 入力が確認できる。
- [ ] AC3: 隔離 release `soda` ＋実 Chromium デスクトップコンテキストで、主要 ARIA ロール／ラベル（`tablist`/`tab`/`switch`/`dialog`）、キーボードによる設定ダイアログ起動・スイッチ切替（`Space`）・`Escape` 閉鎖の連続操作、および閉鎖後の実 PTY 入力復帰が確認でき、全手順で `pageerror` 0・レガシー URL 要求 0 である。
- [ ] AC4: `scripts/smoke_web_mobile_and_a11y.mjs` を `.aidev/config.yml` `smokeCommands` に登録し `./scripts/aidev smoke`（10/10 本）が全通過する。
- [ ] AC5: `docs/migration/progress.json`（`T13.04.mobile-features`・`T13.04.accessibility` → `accepted`、`evidence`・`progressNote` 更新、ベースライン定義不変）・`docs/migration/progress.md`・親台帳 `.aidev/works/20261115-native-sodashitsu/tasks.md` を同期し、`python3 scripts/migration-progress.py --check --previous` を通過する。
