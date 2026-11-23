# 調査 · ローカルグラフの位置の保存

固定TypeScript `176b20258b2082fa92b70abebc07e08e3023caef` から、位置の型、確定と競合、通常再起動、ペインの寿命を確認した。

| 一次資料 | 確かめた動作 |
| --- | --- |
| `packages/protocol/src/graph.ts` の `coord` と `move_node` | x・yは有限の数で±1,000,000以内。グリッドへの丸めは画面の操作時に行い、保存の数値は小数も取る。 |
| `packages/client-core/src/graph/ops.ts` の `applyGraphOps`、`packages/server/src/persist/GraphStore.ts` の `update` と同テスト | 現行の改訂を基準に一括で変更し、成功時に一度だけ確定する。関係ないノードの保存位置を保つ。保存と再起動で位置を復元する。 |
| `packages/web/src/store/graph.ts` の `resolveMoves`、`moveNodes`、`docs/agent-graph.md` の「ノード」 | 現在のノードのUUIDで位置を保存する。別の画面も確定位置を読み取れる。閉じたペインからノードを外す。ドラッグ、囲いの非重複と置き直し、整列の計算は別の工程で必要。 |

## Rustの位置と入口

- `crates/domain/src/graph_links.rs` の `Document`、`Patch`、`apply`、`validate`。現在のグラフ設定は同じ改訂で一括適用と確定をできる。既存の保存ファイルに当該版で新規保存した位置を保持し、空の位置は初期状態として扱える。座標は有限と範囲を一度に検査し、JSONのマップより重複を明示的に拒める形式を使う。
- `crates/server/src/runtime/panes/hub.rs` の `local_graph_links`、`ensure_graph_links` と `graph_io`、`storage.rs` の `save_graph_links`。普通の管理WebSocketだけが位置を編集するよう既存の認可・期限・順序を使える。既存の線の有効端点は端末に限られる。位置は同じ `SessionDocument` のノードに載るアプリにも必要なので、有効なノード集合と連携線の端点集合を別に渡す。
- `crates/server/src/runtime/ws/graph.rs` と関連の `graph_links_get`、`graph_links_update`。位置だけを読む入口はこの同じ確定グラフの状態から取得できる。通常グラフの構成読取り `graph_read` は、保存を待つ間も普通の入力と一緒に応答する。配置の読取りと保存に現行の純粋な構成読取りの経路を流用しない。
- `web/src/graph-links.ts` の `graphLinks` と `crates/sodactl/src/graph_reads.rs`。既存の線と構成の公開応答は項目を厳密に検査する。位置の保存を同じ改訂と書込み経路に結線し、レイアウトの応答は位置と改訂だけにすると、各画面が明示的に扱う契約を保てる。

## 検証方針

境界の小数と不正値、重複と混在する一括更新を単体と通常WSの両方で検査する。固定配布Linuxサーバーで独立管理接続二つと実PTYを使う。認証、保存の統合、再起動、停止・削除、既存の線の読み書きと端末の同時利用を観測する。既存のCLIとVueについても、同じ配布版で通常の現在設定とペインを確認する。
