# 調査 · デスクトップの待機判断

## A1 · 固定TypeScript

固定 `176b20258b2082fa92b70abebc07e08e3023caef` の `packages/desktop-assistant/src/noticeConnection.ts::NoticeConnection` は認証した購読で通知を読む。`noticeFeed.ts::NoticeFeed` は `deferred` と `resolved` を投影し、前者を記憶し後者を除く。`main.ts` の `notice-dismiss` と `notice-open` は描画窓とrevisionを確認して表示を閉じる。共有の書込みと先送りの決め方は `packages/web/src/notify/NotificationController.ts` と `packages/web/src/main.ts` の `notification.update` を参照した。現行Rustの通常接続では `notification_update` と完全な実行・待機IDを用いる。[現行の共有判断](../20261121-native-shared-notification-state/test-result.md)

## A2 · 現行のサービスとデスクトップ

`crates/desktop-assistant/src/notices.rs::{watch_connection,receive,Feed}` は同じWSで実待機と共有判断を購読し、選択と公開状態を照合して表示する。`receive` は現在一度に一つの詳細確認を扱う。`crates/desktop-assistant/src/main.rs::{Launcher,render,add_rows}` がアクセシブルな「端末を開く」と対象の確認を所有する。切断時は一度表示をクリアしてから再接続し、以前の対象を選択できない。[実GTKの確認](../20261122-native-desktop-notice-open/test-result.md)

`crates/server/src/runtime/ws/notifications.rs::Screen` は一件ずつ更新・対象確認を受ける。読取りは保存中でも応答できる。`crates/server/src/runtime/notifications.rs::Writer` は現在の対象を照合し、保存が終わってから結果と共有revisionを出す。通常端末で補った `crates/protocol/src/notifications.rs::Decision::receipt_revision` が、元の完全な対象と意図、およびサーバーの結果を同じ型で照合する。[通常端末の設計](../20261123-native-tui-waiting-decisions/design.md)

## A3 · 検証経路

`scripts/smoke_desktop_notice_browser.py` は隔離X11でGTKのアクセシビリティツリーを同じ実サーバーに接続した配布VueのPlaywrightから観測できる。`scripts/smoke_desktop_notice_open.py` は実待機と認証済みWS、専用窓の状態・結果を照合する。[既存のGTK・Vue試験](../20261122-native-desktop-notice-decisions/test-result.md)
