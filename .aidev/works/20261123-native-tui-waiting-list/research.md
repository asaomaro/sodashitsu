# 調査 · Linux端末で入力待ちの行を開く

- A1。固定TypeScript `176b20258b2082fa92b70abebc07e08e3023caef` の `packages/client-core/src/keys/bindings.ts` は通知一覧を `prefix+shift+o` に結び付ける。`packages/tui/src/modes/NotificationList.ts` は上下、Enter、Escで選択・移動を行う。`NotificationController.ts::focusNotification` が現在の行からペインを確定する。
- A2。Rustの `crates/tui/src/connection/tab/waiting.rs::Waiting` は現在のworkspace、watch、増加するrevisionを確認して既存のライブ通知を受け取る。現行 `crates/protocol/src/notifications/live.rs` の行にworkspace、pane、run、待機通知IDが揃う。
- A3。`crates/tui/src/connection/tab.rs::Endpoint::open_tab` は管理状態から開くタブと対象のrunを選ぶ。`TabConnection::focus_request` と `crates/server/src/runtime/panes/hub.rs::edit_displayed_terminal_tab` は現在のレイアウトと全表示runを照合してフォーカスする。
- A4。待機の実体は `crates/server/src/runtime/panes/notifications.rs::WaitingNotice` と当該ペインの `NoticeState` が持つ。現在の値をフォーカスを確定するactorの同じ要求で確認できる。
- A5。`crates/tui/src/view/tab.rs::show_question` が、表示モードへ移るときに同じ管理WSの描画購読を解除し、背景の更新中もWSを維持する。 `Interactive::begin_overlay` が外側TTYの読み捨て境界を持つ。
