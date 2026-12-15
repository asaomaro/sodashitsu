# 検証記録: 対象となる追加の通知配信を受け取る（T8.17.additional-delivery）

- 対象 HEAD（T1+T2 実装時点）: `2c4f04a0b3321b1aa72c5d283ffc24368be92df4`
- 対象バイナリ:
  - `target/release/soda` SHA-256: `58439e5ffbbf0a15cd5e0313702b8b479a0ac5922c5fd26df18c73ae5e600e35`

## 1. 静的検査・単体試験・ビルド（T1）
- `rustfmt --edition 2024 --check crates/tui/src/notify.rs crates/tui/src/connection/tab.rs crates/tui/src/view/tab.rs` → exit 0
- `CARGO_BUILD_JOBS=2 cargo test --release --locked -p sodashitsu-tui --lib notify` → exit 0（3 passed: `detect_and_override_delivery_modes`, `sanitize_and_sequences_including_tmux_passthrough`, `tracker_baselines_suppresses_active_and_deferred_and_resets`）
- `CARGO_BUILD_JOBS=2 cargo build --release --locked -p sodashitsu-server --bin soda` → exit 0

## 2. 実 `soda` TUI 外側 PTY＋実 Chromium Web Audio `ToneSound` E2E スモーク（T2）
- `python3 -m py_compile scripts/smoke_additional_notification_delivery.py` → exit 0
- `env -u DISPLAY -u WAYLAND_DISPLAY timeout -k 5 180 /usr/bin/python3 scripts/smoke_additional_notification_delivery.py` → exit 0（23s）
  - 出力: `{"ok": true, "tui_outer_delivery": {"osc9": true, "osc99": true, "osc777": true, "bell": true, "tmux_osc9": true, "off": true, "active_pane_suppressed": true}, "web_tone_sound": {"startsBefore": 0, "startsAfterOn": 2, "startsAfterOff": 2, "pageErrors": []}}`
  - 検証内容:
    1. 実 `soda` 通常 TUI（外側 PTY）で Tab 2 表示中に Tab 1 へ実完了通知を発生させ、`WezTerm`（OSC 9）・`KITTY_WINDOW_ID`（OSC 99）・`WT_SESSION`（OSC 777）・`SODA_TUI_NOTIFY_DELIVERY=bell`（BEL）・`WezTerm`＋`TMUX`（tmux パススルー二重 ESC）・`SODA_TUI_NOTIFY_DELIVERY=off`（非出力）・Tab 1 表示中（同ペイン抑止）の 7 パターンすべてを確認
    2. 実 Chromium 採用版 Vue で設定ダイアログ「音で知らせる」を「入」にし、非フォーカス状態で発生した実完了通知で `ToneSound` の 2 音チャイム（`startsBefore: 0 -> startsAfterOn: 2`）が発火すること、「切」では発火しないこと（`startsAfterOff: 2`）、`pageErrors == []` を確認

## 3. 進捗台帳整合・標準スモーク（T3）
- `python3 scripts/migration-progress.py --check --previous <base-main-4dd46378>` → exit 0
  - `OK: 受入重み 62.74/67 (93.6%）、完全受入 50/67 (74.6%)。行内訳: 完全 50、部分 17、未受入 0。段階: 受入済み 196/225 件（件数は参考値。重み率の分母は行数）`
- `env -u DISPLAY -u WAYLAND_DISPLAY ./scripts/aidev smoke` → exit 0（17/17 PASS, 4m39s）
