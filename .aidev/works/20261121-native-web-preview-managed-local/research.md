# 調査 · サーバー内のWebプレビューヘルパー管理接続

## 調べたこと

- TypeScriptがサーバー内で手動ヘルパーと処理を共用する接続方法。
- 現在のRustで表示先・実行・接続を表す型と、保存や送受信に掛ける期限・取消・公開の境界。
- 正しい管理接続を閉じたときに実接続が閉じる条件と、他の独立した表示への範囲。

## R1 · 固定のTypeScript版

`176b20258b2082fa92b70abebc07e08e3023caef` の `packages/server/src/composeServer.ts:815–834` では、ローカル経路が現在の管理プロセスの `surface.invoke` を閉じたヘルパー操作から直接呼ぶ。別機器側は同じSSH接続に `DesktopBridgeRpc` の専用channelを開く。ローカル接続に生のPTYやHTTPクライアントを増やさない。閉鎖では `previews.clientGone` により、ヘルパーのために作った論理接続だけを終了する。

`packages/server/src/preview/ManagedPreviewHelpers.ts:76–147` は表示元の管理接続と表示先の組を起動と終了の所有者に据える。稼働中のgatewayは `LoopbackGateway`、上流要求は `rpcPreviewTransport` を使い、手動CLIと同じ処理へ繋がる。管理接続が切れた場合や停止時は全gatewayまで閉じた結果を待つ。探した範囲では、ローカル接続に資格ファイルや別のサーバーを用意する処理は無い。

## R2 · Rustの現在の管理接続と同じ権限の再利用

- `crates/server/src/runtime/lifecycle.rs::{Clients::register,ClientLease::grant,ConnectionGrant::preview_ended}` は通常WebSocketに同じ利用者の現在の資格を付け、一意の接続IDと失効を担当する。`ClientLease::drop` が元のIDだけを取り除く。WebSocketの通常終了、ログアウト、同じruntimeの停止によって現行性が終わる。
- `crates/server/src/runtime/caller.rs::{CallerGrant::check_connection,CallerGrant::belongs_to}` は現在の資格と同じruntimeにある現行接続を照合する。同じログインのWebSocketが複数ある場合、ログインだけでは表示先の所有者を識別できない。`panes/preview/viewers.rs::{Viewers::apply,Viewers::owner}` のviewerは現在の表示許可に付く別のUUIDであり、UUIDから `ViewerOwner.connection` と `scope` を得られる。
- `crates/server/src/runtime/panes/preview.rs::Registry::apply_helper` は表示許可のOrigin、現在のpane run、viewerとhelperの両方の生存、同じ管理realmと期限を確認して割当てを作る。通常の手動CLIは別ログインからも接続できる。サーバー内の自動経路では開始を頼んだブラウザー接続とviewer所有者の一致が別途必要になる。両接続に掛ける現在性の共通処理は `panes/work_binding.rs::BindingScope::publish_preview_owners`。
- `crates/server/src/runtime/ws/preview.rs::{Method,start,next,deliver}` はJSONの解析、型ごとの固定上限、bounded paneキュー、IDを付けた応答、`publication::Authority` の順で実行する。`Pending` を破棄すると `RunSendGate` が閉じる。通常のルートでは4秒上限で処理を取消し、結果が不明ならWebSocketを閉じる。`runtime/ws/publication.rs::Authority::publish` は実行期限とhelper・viewer・appの所有権を実際の公開直前に検査する。HTTP/WSのアプリ処理は `panes/mod.rs::{preview_http,preview_socket}`。
- `crates/preview-helper::{run,Rpc}` は任意の管理接続から閉じた操作だけを呼ぶ。試験で管理接続を注入した場合も返信期限を待てる。応答が欠ける場合に要求は再送しない。実行の停止、作成途中と閉鎖途中を含むループバック待受、上流を解放する。[共用入口の検証](../20261121-native-web-preview-managed-core/test-result.md)

## R3 · 検証を組み立てる場所

`crates/server/src/runtime/panes/tests/preview_fixture_backend.rs` と同ディレクトリの既存preview試験は隔離state、通常のログイン、実WebSocket、実上流とpublicationの保留を持つ。`scripts/smoke_web_preview_gateway.py` は実OpenSSH・実Chromiumの手動入口、`crates/preview-helper/tests/shared_run.rs` は独立Rust呼出しと実TCPの回収を観測する。ローカル管理経路の試験では、新しい制御用HTTPポートを作らず、実ブラウザーを表す通常の認証済み管理接続とそのviewerを取得できる内側試験が適する。現在の配布スモークと資産は先行作業から再利用できる。

## 設計への申し送り

- 共通dispatchの権限検査を保持し、通常のWS経路とサーバー内経路のパラメータ・トランザクション・公開の差を増やさない。管理起動の資格は `ConnectionGrant` とviewerの所有を既存のregistryから受け取る。古いview IDや別の画面を渡しても追加の管理接続や割当てを作らない。
- 共有 `Rpc` の開始期限と応答期限、結果不明、途中取消を、内部呼出しのキューと実行を境界に定義する。オフラインになった対象や誤要求で保留中の公開の権限が復活しないことも試験する。
