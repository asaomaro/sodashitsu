# 調査 · Linux端末版で操作待ちの件数を見る

- 固定TypeScript `176b20258b2082fa92b70abebc07e08e3023caef` の `docs/tui.md`「通知」と `packages/tui/src/actions/TuiDispatcher.ts` には、エージェントの待機を表示し、対象へ移る操作がある。本作業は入力待ちの件数表示を扱う。
- `crates/server/src/runtime/ws/notifications/live.rs::Live` は管理WS1本の現在のworkspaceに対し、待機の初期スナップショットと変更を送る。通知のために別の問い合わせを周期実行する必要はない。
- `crates/protocol/src/notifications/live.rs::Snapshot` はworkspace、watchのUUID、単調なrevisionと最大64件の待機を検証する。GTK通知の `crates/desktop-assistant/src/notices.rs::Feed` は同じ現行型を使う。
- `crates/tui/src/connection/tab.rs::TabConnection` は通常TUIの管理WS、受信と要求ID、投影購読の送信順を所有する。既存接続に一度購読を載せ、再接続とタブ・ワークスペース切替では新しい接続に引き継ぐ。
