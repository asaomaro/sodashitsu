# 要件定義: 対象となる追加の通知配信を受け取る（T8.17.additional-delivery）

## 目的
`T8.17`（会話の要約セッションと通知配信）の最後の残りマイルストーン `T8.17.additional-delivery`（「対象となる追加の通知配信を受け取る」）について、既存 Node 版 Sodashitsu と同等の追加通知配信経路（① TUI 外側端末エスケープ列配信 `OSC 9` / `OSC 99` / `OSC 777` / `BEL`＋tmux パススルー＋制御文字サニタイズ、② 採用版 Vue の Web Audio 通知音 `ToneSound` 配信）を Rust 製品で実装・検証し、`T8.17` を完全受入（9/9）とする。

## 対象範囲
- マイルストーン: `T8.17.additional-delivery`（`docs/migration/progress.json`、重み `1/9`）
- 対象機能（Node 版 `/workspaces/sodashitsu/packages/` の全通知配信経路と照合済み。Slack/Discord/Webhook/Web Push は存在せず、Web トースト・ブラウザー OS 通知・Web 音 `ToneSound`・TUI 一覧・TUI 外側端末 `OSC 9/99/777/BEL`・GTK 通知が全範囲）:
  1. TUI 外側端末通知配信（`crates/tui/src/notify.rs`, `crates/tui/src/view/tab.rs`, `crates/tui/src/connection/tab.rs`, `crates/tui/src/lib.rs`, `docs/tui.md`）
  2. 採用版 Vue の Web Audio `ToneSound` 通知音配信（既採用 `web/adopted/packages/web/src/notify/ToneSound.ts`・`NotificationController.ts`・`SettingsDialog.vue` の実 Chromium 結合検証）
- 非対象:
  - 既存 Node 版に存在しない外部 Webhook / Slack / Discord / Web Push 配信の新設
  - macOS 実機通知（macOS 実機なし）

## 受入基準
- [ ] AC1: TUI 外側端末通知配信の実装と単体試験 —
  1. `crates/tui/src/notify.rs` に、環境変数自動判定（`TERM_PROGRAM`=`ghostty`/`iTerm.app`/`WezTerm`・`GHOSTTY_RESOURCES_DIR`・`TERM`=`xterm-ghostty`/`*wezterm*` → `OSC 9`、`KITTY_WINDOW_ID`・`TERM`=`xterm-kitty` → `OSC 99`、`WT_SESSION` → `OSC 777`、不明 → `None`）および `SODA_TUI_NOTIFY_DELIVERY`（`auto|osc9|osc99|osc777|bell|off`）上書きを実装すること。
  2. タイトル・本文の制御文字（C0 `<=0x1F`, DEL `0x7F`, C1 `0x80..=0x9F`）を除去し `\n`/`\r`/`\t` を空白化、`OSC 777` では `;` を `，` へ置換、`TMUX` 環境変数設定時は `ESC P tmux; ... ESC \`（内部 ESC 二重化）で包むこと（`bell` は `\x07`、`none` は空）。
  3. `crates/tui/src/view/tab.rs` で `TabEvent::WaitingChanged` 受信時に初回ベースラインを消費し（接続時・機器切替時の既存通知は再送しない）、新規の未閲覧 `Waiting` / `Completed` 通知が現在選択中以外のペインで発生した場合にのみ外側端末へエスケープ列を書き出すこと。現在表示中のペイン・`off`/`none`・初回ベースラインでは一切出力しないこと。
- [ ] AC2: 実 `soda` TUI 外側 PTY＋実 Chromium 採用版 Vue での E2E 検証 — `scripts/smoke_additional_notification_delivery.py` により、① 実 `soda` 通常 TUI（外側 PTY）で `TERM_PROGRAM=WezTerm`（OSC 9）・`KITTY_WINDOW_ID=1`（OSC 99）・`WT_SESSION=1`（OSC 777）・`SODA_TUI_NOTIFY_DELIVERY=bell`（BEL）・`TMUX=/tmp/tmux-test`（tmux パススルー二重 ESC）・`SODA_TUI_NOTIFY_DELIVERY=off`（非出力）の各構成で、別タブのバックグラウンドペインに発生した実完了通知が正確な生バイト列として外側 PTY へ届くこと（現在表示中ペインおよび `off` では非出力）、② 実 Chromium 採用版 Vue で設定から通知音を有効化し、ブラウザー別タブへフォーカスを移した非フォーカス状態（`!document.hasFocus()`）で発生した実完了通知により `ToneSound`（Web Audio `AudioContext` 再生）が発火し、通知音オフまたは対象ペイン表示中（フォーカス状態）では発火せず `pageErrors == 0` であること。
- [ ] AC3: 台帳・回帰・独立レビュー — `T8.17.additional-delivery` を `accepted` に同期し、`T8.17` を `受入済`（9/9 完全受入）へ更新して `migration-progress.py --check --previous`、`aidev smoke`（17/17）、独立最終レビュー（`FINDINGS: 0`）、`aidev verify --strict` を通す。
