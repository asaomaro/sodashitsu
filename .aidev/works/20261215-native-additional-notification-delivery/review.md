# 独立最終レビュー: 対象となる追加の通知配信を受け取る（T8.17.additional-delivery）

## R1（fresh Independent Final Reviewer `8a9207b4-b68f-458f-9d04-f74b2226c4f9`）
- **AC1**:
  - `crates/tui/src/notify.rs`: 環境変数自動判定（`OSC 9`/`OSC 99`/`OSC 777`/`None`）、`SODA_TUI_NOTIFY_DELIVERY` 上書き、C0/DEL/C1 制御文字除去、OSC 777 `;`→`，` 置換、`TMUX` パススルー二重 ESC、`Tracker` のベースライン消費・先送り済み除外・アクティブペイン抑止・8 文字ペイン ID フォールバック・`reset()` を確認。
  - `crates/tui/src/connection/tab.rs` の初回空スナップショット時 `TabEvent::WaitingChanged` 発火と `crates/tui/src/view/tab.rs` の通常ループ／`paused_overlay_event` 双方での `deliver_outer_notifications()`・`Option<Exit>` 伝播・`reconnect`／別ワークスペース切替リセット、および `docs/tui.md` 追記を確認。
- **AC2**: `scripts/smoke_additional_notification_delivery.py` の実 `soda` TUI 外側 PTY 7 パターン（`osc9`, `osc99`, `osc777`, `bell`, `tmux_osc9`, `off`, `active_pane_suppressed`）および実 Chromium 採用版 Vue `ToneSound`（非フォーカス通知音 ON `startsAfterOn: 2` / OFF `startsAfterOff: 2`, `pageErrors: []`）を確認。
- **AC3**: `docs/migration/progress.json` / `progress.md`（`62.74/67 = 93.6%`, 完全受入 `50/67 = 74.6%`, `196/225`, `T8.17` 9/9 `受入済`）および親 `tasks.md` の整合、旧互換コード非混入を確認。
- **NIT（2件、差し戻し不要）**: スモーク内コメントのキー表記、未追跡 `node_modules/.vite` のステージ除外。
- **判定**: `FINDINGS: 0`（PASS）
