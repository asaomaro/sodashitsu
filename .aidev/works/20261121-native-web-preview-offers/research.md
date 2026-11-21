# 調査 · 表示先へプレビューの起動情報を渡す

## 固定版で対応する処理

| 固定版の処理 | Rustでつなぐ場所 |
| --- | --- |
| `packages/server/src/preview/PreviewService.ts::ready` は所有ヘルパーの起動オリジン・URL・絶対期限を検証し、準備依頼一件に起動情報を保持する。 | `crates/protocol/src/web_preview` の閉じた型と `runtime/panes/preview/preparations.rs` のHub所有。既存の準備IDと現行ヘルパーを使う。 |
| `poll` は同じブラウザーの表示先を更新し、その表示先の起動情報だけを返す。 | `runtime/panes/preview/viewers.rs` の表示IDと期限、`runtime/ws/preview.rs` の現行WS、`ws/publication.rs` の通常・B送出。 |
| `ack` は元の表示先からの受理で依頼元へ所定の結果を返し、依頼の期限を起動情報の有効期限に進める。 | 既存の準備枠と期限を保持し、受理済み状態のリセットを許さない。依頼元が待ち続けるペイン内CLIの経路は後でこの状態に接続する。 |
| `clientGone/closeView/authorize` は表示元とヘルパーの現在資格がある間だけ転送を許す。依頼元の終了で回収するのは未受理の依頼。 | 受付・表示・送信で所有情報を再利用し、受理後の送出や取消のルールを未受理と区別する。 |
| `packages/client-core/src/preview/LoopbackGateway.ts::bootstrap` はブラウザーの一時起動情報を生成する。 | このworkでは隔離の試験クライアントがプロトコルに沿う起動情報を送る。実ゲートウェイとデータ転送は次のwork。 |

## 実装前に固定する点

- 既存の `preview_watch`／`preview_unwatch` の表示所有者、`preview_helper_work` の取得済み印、`preview_prepare` の元WSを使う。未受理の状態・期限を再生成しない。
- 時刻の差分は起動情報の受付時に上限を検証し、受理・取得・回収は既存の単調時計で順序付ける。上限の単位と符号を型に閉じる。
- 固定版の `poll` は最大16件の起動情報を返す。WSのメッセージ上限・ログを確認し、チケットを配る先を拡大しない。上限を変える場合は TypeScript との差と理由を記録する。
- 固定版の起動オリジンはURLの正規化結果と完全一致する。末尾に区切りを付けず、16進数は小文字、ポートは正の16ビット値で、明示した既定HTTPポート80も正規形から外れる。URLは同じオリジンに固定パスとチケットのフラグメントを足した完全一致で検証できる。`crates/protocol` の既存依存で足りる。
- 固定版のチケット経路は `LoopbackGateway` がオリジンごとに生成し、HTMLがフラグメントを消してから同じオリジンへ送る。この工程のHubは起動情報を配送するだけなので、チケットを消費するHTTP操作やcookieを実装する責任はゲートウェイの工程に置く。
- 現行の `Proof` と `BindingScope::publish_preview_owners` は物理送出まで現在の実runと同じ物理peerを固定する。受理後だけ元依頼の資格を外し、ブラウザーとヘルパーの組は同じ保護を使う。元依頼から読む状態は、その接続の資格を別途照合する。
