# 調査 · 遠隔端末への画像貼り付け

## A1 · 固定TypeScriptの分割転送

固定 `176b20258b2082fa92b70abebc07e08e3023caef` の `packages/server/src/image/ImageUploads.ts::{begin,chunk,commit,cancel,onClientGone}` は画像を接続とIDに紐付け、受信済みのオフセット次第で分割を受理する。`packages/web/src/term/ImagePaster.ts` は対象と入力の世代を捕捉し、パスだけを返した後で同じペインに貼る。機器の切替で保留済みの入力を破棄する。現在のRustでは [A2](#a2--現行の転送と既存の画像保存) のフレーム上限に揃える。

## A2 · 現行の転送と既存の画像保存

`crates/server/src/runtime/http/clipboard_image.rs` は通常ログイン、現行WSとrun、形式、画像の上限と期限を扱う。`runtime/clipboard_images.rs` の保存brokerが一件の枠を保持し、OSの所有権と現行の状態を照合してprivateな保存先に原子的に置く。`runtime/panes/hub.rs::ClipboardRun` は通常ログインの接続だけを対象にする。元のHTTP APIはactorから隠している。[ローカルの受入](../20261119-native-terminal-clipboard-image/test-result.md)

`crates/server/src/runtime/ws.rs::large_relay_input` は既知の型に限り `runtime/machines/proxy/websocket.rs` の大型リクエストを中継する。既存のpreview WSで256KiBのデータと360KiBのリクエストを扱う。同じ管理WSの `runtime/panes/notifications.rs::Hub::notification` は接続と同一の `TerminalClient` actorか、通常のログインを個別に検証する。`runtime/lifecycle.rs::ConnectionGrant::publish_with_attachment` は物理接続と認証に束縛した公開に使われている。新しい画像転送はこの境界を使い、既存HTTPの接続資格を変えない。

## A3 · 端末と試験

`web/src/client.ts::{inputClipboardImage,prepareImage,inputEntry,pump}` は従来の画像取得と端末の入力順を保持し、遠隔表示では画像を受け付けない。`WorkspaceSession.vue` の画像許可とそのクライアント経路を遠隔にも結線する。`web/tests` の実機器・通知のSSH fixtureとローカル画像のE2Eを使用する。表示と入力の観測方法は既存のローカル画像を踏襲する。
