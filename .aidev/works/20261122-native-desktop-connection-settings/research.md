# 調査 · Linuxのネイティブ接続先設定

- 固定TypeScript版 `176b20258` の `packages/protocol/src/desktopAssistant.ts::DesktopAssistantPreferences` に `serverOrigin` がある。 `packages/desktop-assistant/src/main.ts::updateChat` は設定された接続先を通知・会話のクライアントに渡す。 `preferences.ts::PreferencesFile` は設定の検証、保存の直列化と一時ファイルからの置き換えを担当する。
- Rustの `crates/management-client/src/loopback.rs::Loopback::parse` は数値ループバックのHTTPとポートを検証する。 `crates/desktop-assistant/src/main.rs::Options` と `linux/conversation_window.rs::Options` は、この検証を使い、認証を環境変数から取得する。
- 既存Rustの `crates/persist/src/atomic.rs::PreparedWrite`、`file::ReadPolicy`、`lock::LockLease`、`operation::OperationPool` が範囲を限定した読み取り、排他、実体の最終照合、原子的置換、完了の確認を提供する。参照実装は `crates/persist/examples/persistence_smoke.rs`。
- 現行Rustのデスクトップ設定は新しいスキーマにする。既存の認証と保存ファイルを分ける。URLの明示があれば、ファイルを読む必要はない。

## 実装アンカー

- ファイルの読取り・保存。 `crates/persist/src/file.rs`、`atomic.rs`、`lock.rs`。GTK用の新規小モジュールから呼ぶ。
- GTKの起動と通知・会話の設定利用。 `crates/desktop-assistant/src/main.rs` と `src/linux/conversation_window.rs`。
- 隔離の実GTK・サーバー試験。 `scripts/smoke_desktop_notices.py`、`scripts/smoke_desktop_conversation.py`。
