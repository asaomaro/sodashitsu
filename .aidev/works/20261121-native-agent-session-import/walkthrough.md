# 差分の読み方 · 受け取った会話のPJ保存

1. `crates/protocol/src/agent_transfer.rs` の `Manifest` と受取り3要求で、書き出しの種類・会話UUID・SHA-256・資源一覧と片の型を確認する。両方向で同じマニフェスト検査を使う。
2. `crates/server/src/runtime/ws/transfer.rs` と `runtime/machines/proxy/websocket.rs` で、現行の通常・B端末接続を共有する。大きい入力の例外は中継とBの入口で受取り片に絞る。短い開始応答に受領UUIDと確認用の相対ディレクトリーを返す。
3. `runtime/work_transfer/import.rs` が元の接続と期限、記録→メモの位置、共有の転送枠を所有する。受け付けた片は匿名FDへ書く。準備段階の取消で返信が先に返っても、実I/Oが終わるまで枠を保持する。
4. `crates/agent-usage/src/source/export.rs::verify_transfer` が完結したJSONLと会話ID・SHA-256を照合する。 `runtime/work_transfer/archive.rs` は指定PJのFDを固定し、 `crates/persist/src/atomic/directory.rs` が準備集合を作成専用のrenameで公開する。公開受付時点の接続とPJ世代、実配置の直前の名前と物理ディレクトリーは別に確認する。
5. 配置後の物理同期とWS応答の到達は別の結果として扱う。結果不明時は、開始時の相対パスから同じPJの案内を読める。 [受け入れの観測](test-result.md) [CLIから使うAPI](../../../docs/agent-reports.md#別の作業先への会話の受け取り)
