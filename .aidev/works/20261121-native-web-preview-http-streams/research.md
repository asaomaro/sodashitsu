# 調査 · 許可済みWebプレビューのHTTP転送

## 固定版で対応する処理

- `packages/server/src/preview/PreviewStreams.ts` は現在の依頼を入口として一つの実ループバックHTTP接続を作り、ヘルパー別とサーバー全体の有限なストリームを管理する。`begin`は認可・管理ポートの再検査・先行ヘッダー送信、`write`は順序のある有限アップロード、`read`は待機・応答ヘッダー・データ・終端、`cancel`は所有者の閉鎖。`PreviewService::authorize`は起動情報、現在の候補世代、表示元とヘルパーを調べる。
- `packages/client-core/src/preview/RpcPreviewTransport.ts` はアップロードとレスポンスを独立に進める。待機結果で25ms後に読み直し、本文は既にあるデータだけをまとめる。SSEの一行目や早いエラーを本文終了より前に渡す。
- `crates/server/Cargo.toml` にはHTTP/1のクライアントを含むHyperおよびTokioアダプタがある。既存のWSの通常経路と例外的な大きいフレームの検査、`ws/publication.rs` の物理書込みの認証で、上流ネットワークと出力それぞれの所有を保持する。
- `crates/server/src/runtime/panes/preview/preparations/offers_state.rs` の現行の起動情報と `Proof` を参照し、受理の前後での依頼元の違いを引き継ぐ。保護ゲートの内部で外部I/Oの完了を待たず、非ブロッキングの開始・読み書きと出力の結果を現行の権限に結び付ける。
- 受理前から開始したストリームにも、途中の受理が反映される必要がある。現在の単発WS応答用の証明は、成功を組み立てた時点の受理条件を保持する。長寿命のHTTP転送には同じ依頼の受理状態と両期限を物理の読み書き時に参照する証明を用いる。受理前に開いたSSEで、受理後に依頼元だけが終了しても同じストリームが継続することを試験する。
- `crates/server/src/runtime/machines/proxy.rs::request_once` は同じHyper HTTP/1クライアントのヘッダー上限、`TokioIo` と物理送出境界の実装例。新しいHTTP依存は不要。

固定版の `PreviewStreams.ts::begin` は制御による無操作監視とは別に `ClientRequest.setTimeout(30_000)` を持つ。`RpcPreviewTransport` は25ms間隔で `wait` を再試行する。HTTP転送だけに有界なデータ用の枠を設け、実上流I/Oの無通信による回収は独立させる。
