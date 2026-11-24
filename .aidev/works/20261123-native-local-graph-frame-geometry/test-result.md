# 検証 · ローカルグラフの囲いと置き場所の計算

固定製品コミット `c85ffb66087a0e783d3e09221ff9a760a8085023`。固定TypeScript `176b20258b2082fa92b70abebc07e08e3023caef` の `graphLayout.ts` と `geometry.ts` を隔離して実行し、数値をRustの期待値と照合した。

- AC1。ノードの外接、枠の余白と見出し、子を含むworktreeの親枠、枠の最小幅を照合した。比較対象は最上位枠同士と同じworktreeの兄弟。接辺の面積は0、離隔20の面積は正となった。無関係なペイン、非有限や範囲外の点では囲いを広げない。
- AC2。固定版と同じ5点を同じ升へ置き、右と下に枠が並んだ例で、既存の相対位置を保って同じワークスペースだけを `(-260,-120)` 移した。極端な境界から戻すときは移動後の全点が保存範囲内となった。空きを使い切った場合の未解決、未知の対象、軸の64候補の上限も確認した。
- AC3。重なりが広がらない希望位置と、既に重なる枠から縮める操作をそのまま採用した。兄弟の重なりが広がる要求を補正し、同距離の上下から符号付きyが小さい候補を選んだ。小数の二点は共通の移動量で200pxの相対距離を保った。新たに重なる二つの囲いを共通の補正で離せない場合、範囲外の希望点、閉じたIDを含む希望を拒否した。
- AC4。同じ確定コミットからドメイン試験と配布版を実行した。設定の位置保存と通常端末の回帰は既存の起動確認で検証した。囲い計算の通常管理とVueへの結線は後続工程で行う。

## 負の対照

固定外部作業ツリーで、重なりが増えないことの先行確認を外した場合、二つの囲いを重ねる一括指定が成功して試験が失敗した。補正を1点にだけ返した場合、二つの実座標の照合に失敗した。変更箇所を復元しファイルが同じであることを確認した。

```text
---- graph_layout::tests::jointly_moved_workspaces_cannot_create_a_new_overlap_between_themselves stdout ----

thread 'graph_layout::tests::jointly_moved_workspaces_cannot_create_a_new_overlap_between_themselves' (490708) panicked at crates/domain/src/graph_layout/tests.rs:363:5:
assertion `left == right` failed
  left: Ok({00000000-0000-0000-0000-00000000000b: Point { x: 100.0, y: 80.0 }, 00000000-0000-0000-0000-000000000015: Point { x: 300.0, y: 80.0 }})
 right: Err(NoSpace)

---- graph_layout::tests::drop_uses_one_correction_for_all_requested_nodes_and_preserves_fractional_offsets stdout ----

thread 'graph_layout::tests::drop_uses_one_correction_for_all_requested_nodes_and_preserves_fractional_offsets' (490818) panicked at crates/domain/src/graph_layout/tests.rs:273:5:
assertion `left == right` failed
  left: {00000000-0000-0000-0000-000000000015: Point { x: 100.375, y: 260.625 }, 00000000-0000-0000-0000-000000000016: Point { x: 100.375, y: 300.625 }}
 right: {00000000-0000-0000-0000-000000000015: Point { x: 100.375, y: 260.625 }, 00000000-0000-0000-0000-000000000016: Point { x: 100.375, y: 460.625 }}
```

## 固定版のビルドと実行

外部の固定作業ツリーで `aidev smoke` が終了コード0で通過した。ドメイン65件とLinux配布版2シナリオの計67件。ドメインのうち配置の検証は12件。配布版は通常のreleaseプロファイルでビルドした。

配布ファイルのSHA-256は `soda` が `f29cace7e650cf1a994ae81528a5ce7d5d01cf983621c25d4ae5b5709c8d8419`、`sodactl` が `8a7df456d01098c8784bcb26c0eaae667c47429c373e5720f6ca497652c903de`。

```text
test result: ok. 65 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out
ok graph positions: independent sockets, exact bounds, conflict, stopped pane, deleted pane, ordinary CLI
ok graph positions: restart keeps the exact fractional coordinates and excludes cleared and closed panes
smoke: pass (exit 0)
```
