# 事前調査 · Linuxでエージェントの待機を表示する

- 固定TypeScript版 `176b20258b2082fa92b70abebc07e08e3023caef` の `packages/desktop-assistant/src/noticeConnection.ts` は認証済みの読み取り接続を1本持つ。接続世代、初回握手期限、ハートビート、バックオフを独立して管理し、停止時は古い世代を無効にした後に接続を閉じる。`noticeFeed.ts` は待機通知の識別子と現在のペイン情報を結び、表示用文字列を整形している。`main.ts::localWindow` は通知を独立ウィンドウとして生成する。
- Rust版の `crates/protocol/src/notifications/live.rs` は `notification_live_subscribe` と `notification_live_changed` を定義している。選択はworkspace/watch UUIDの対で固定し、1購読につき最大64件を返す。実績のある `web/src/notifications.ts` と `web/src/client.ts` の購読の照合・世代管理から現行プロトコルを確認できる。
- 同じ管理面の接続について `crates/tui/src/connection.rs` は数値ループバック、固定cookieの文字集合、受理したWebSocketプロトコル、初回期限とkeepaliveを扱う。ペイン操作を始める前の共通する処理を使うことを検討できる。
- 実行環境にGTK 3.24.41とXvfbがあり、ローカルCargoキャッシュにgtk 0.18.2がある。Rustのネイティブウィンドウを利用中のデスクトップから隔離して動かせる。Linuxのウィンドウ表示の追加依存は別バイナリに閉じる。
- ローカルのgtk-rs 0.18.2でGTKウィンドウをコンパイルし、隔離X11と独立D-BusのAT-SPIでウィンドウと日本語ラベルを観測した。試行ログは `/tmp/soda-native-gtk-pilot-observed.log`。
