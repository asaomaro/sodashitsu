# 判断記録: 対象となる追加の通知配信を受け取る（T8.17.additional-delivery）

## D1. Node 版 Sodashitsu との提供範囲照合
- **決定**: Node 版 `/workspaces/sodashitsu/packages/` の全通知配信経路を照合した結果、既存製品に Slack/Discord/Webhook/Web Push は存在せず、未検証の追加配信経路は ① TUI 外側端末エスケープ列配信（`packages/tui/src/notify/terminalNotify.ts`: `OSC 9`/`OSC 99`/`OSC 777`/`BEL`＋tmux パススルー＋制御文字サニタイズ）、② 採用版 Vue の Web Audio 通知音（`ToneSound.ts`）である。この 2 経路を実装・E2E 検証して `T8.17.additional-delivery` を受入し、`T8.17` 全 9/9 段階を完全受入とする。

## D2. TUI 初回空スナップショット時のベースライン確定とオーバーレイ中配信
- **決定**: `TabConnection::receive()` で初回 `Waiting` 応答が空（`[]`）でも `State::Active` へ遷移した時点で `TabEvent::WaitingChanged` を 1 度発火し、`Tracker` の初回ベースラインを確実に消費する（既存 `waiting.rs:183` 単体試験は不変更）。また `paused_overlay_event` でも `deliver_outer_notifications()` を呼び、オーバーレイ表示中に別ペインで発生した通知も外側端末へ届ける。再接続（`Viewer::reconnect`）および別ワークスペース切替（`Viewer::display_tab_with_stopped`）時は `outer_notify.reset()` でベースラインを再武装する。
