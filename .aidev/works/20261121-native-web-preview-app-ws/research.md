# 調査 · 許可済みWebプレビューのアプリWebSocket

固定TypeScript版はコミット `176b20258b2082fa92b70abebc07e08e3023caef` を参照する。

- `packages/server/src/preview/PreviewStreams.ts` の `wsBegin` は現在認可とポートを再検査し、`ws://127.0.0.1` のアプリポートに接続する。上流リダイレクトや圧縮を使わず、アプリから選ばれたサブプロトコルを返す。`wsWrite` はバイナリー指定を保って送信し、`wsRead` は一つのメッセージ、待機、終了を返す。HTTPとWSの合計64件、ヘルパー単位24件、無操作30秒を共有する。
- `packages/protocol/src/preview.ts` は最大256KiBのメッセージ、最大8個のサブプロトコル候補（各128文字）を定義する。サーバーの `PreviewStreams` は受信キューを1MiBと256件、累積入力64MiBと出力256MiBに制限する。空メッセージも1件として扱う。
- `packages/server/src/preview/PreviewStreams.test.ts` には選択された `selected` の返却、0と255を含むバイナリー、受信メッセージがすべて空でも件数を制限する試験がある。
- `packages/client-core/src/preview/RpcPreviewTransport.ts` は送受信を独立に進め、待機は50ms後に読み直し、終了と取消を上流へ伝える。`LoopbackGateway.ts` はサブプロトコルの選択を受け取ってからブラウザー側をアップグレードする。
- Rust側はHTTPで用いる候補・起動情報・三者の証明を再利用できる。既存の `runtime/machines/proxy/websocket.rs` にも `tokio-tungstenite` の設定と非ブロッキング送出があり、新しい依存関係は不要。合計枠と物理I/Oの監視をHTTPと共有し、アプリ側のフレームを制御側のサイズ制限と混同しない。
