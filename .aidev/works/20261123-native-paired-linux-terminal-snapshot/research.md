# 調査 · 端末スナップショットの直結比較

## A1 · 固定の条件と既存の採取

親のAC14、固定 `fixtures/perf/conditions.json` と [性能予算](../20261114-rust-migration/design.md#性能予算--比較方法) は30件、1・9・32実ペイン、固定の率と許容を定義する。 [直結の管理RPC](../20261123-native-paired-linux-layout-rpc/test-result.md) は `tools/perf/linux_paired_idle.py` と `linux_tab_rpc.py` で操作用TUI、寸法維持、専用プローブの三つの認証ソケットとタイムスタンプを扱う。両版の通常処理で寸法維持を切り離さず、プローブを同じ3本目として一度接続する。Node・Rustの固定物と採取前後のソケット、全試行ジャーナルを再利用する。

## A2 · 現行のネイティブ購読

`crates/server/src/runtime/ws.rs` の `PaneSubscribe` と端末描画は、正確なpane/run、開始、行、完了とACKを持つ。 `scripts/native_ws.py::WebSocket` は現在のJSONと行キーの検証、 `tools/perf/linux_rpc_wire.py::RpcWire` はソケットの直結と受信最大長を扱う。フレームと同一対象の応答を観測後、購読解除して次のスナップショットを新規に受ける。

## A3 · Node固定版の購読

固定 `176b20258b2082fa92b70abebc07e08e3023caef` の `packages/server/src/surface/methods/subscribe.ts` は `pane.subscribe` と `pane.unsubscribe` を持つ。 `packages/protocol/src/frames.ts` の種別0x02はペインID、寸法とUTF-8の端末直列化を持つ。試験用実PTYの表示文字と大きさを両実装で照合してから結果を集計する。

最初の下見はRustで通常バッファの実履歴が1行、Nodeが0行で、同条件の検査が失敗した。Rustのその行は空。既存fixtureの全画面消去の直後に両版共通で履歴消去を追加し、初期マーカー・寸法・カーソルと履歴0行を確認する。これは採取前の隔離した実PTY出力で、製品による画面消去の処理は変えない。

最初の正式候補は購読と解除の2要求を80ms間隔で繰り返した。Rustの3組とも待機3回、測定6回の次の解除で切断した。初回構成取得を含めた21件目に一致し、`crates/protocol/src/lib.rs::MANAGEMENT_REQUESTS_PER_SECOND` の現行20件/秒を踏む。試行を保存し、同じ接続と測定対象を125ms間隔で固定する。
