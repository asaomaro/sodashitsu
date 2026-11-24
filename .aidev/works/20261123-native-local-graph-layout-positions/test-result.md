# 検証 · ローカルグラフの位置保存

固定製品コミット `49458be5e6f892bba7ed5ce48584915fe27c840a`。固定TypeScript `176b20258b2082fa92b70abebc07e08e3023caef` のグラフ文書、位置の範囲、`moveNodes` と一括更新を参照した。

- AC1。配布版の独立した管理接続で端末の小数座標、有限範囲の両端、停止と削除、解除を確認した。通常再起動後は同じペインに同じ小数値があり、解除・削除したペインは現行の位置に含まれなかった。実ChromiumのNode SDKアプリと同じペインIDを使い、通常管理WebSocketで保存した座標と再読取りを照合した。
- AC2。同じ改訂に対する同時更新は一方だけ確定した。閉じたペインへの操作を含む混在更新と範囲外の一括指定は拒否され、確定位置と同じ線を再取得した。実PTYは位置保存待ち中も入力とACKを処理した。物理配送の本文とEnterの間に位置が確定しても、配送先の入力と記録は最後まで到達した。
- AC3。未認証と現在の資格の失効、失効直前に捕捉した読取り応答、別機器の端末役を確認した。配布CLIから従来の構成と線を読み、Chromiumで現在ノード、線の表示・編集・結果と端末のフォーカスを観測した。固定ツリーでWebアセットを再生成し、コミットと一致することを確認した。

## 負の対照

固定外部作業ツリーで現在のペインの存在チェックを外すと、閉じたペインを含む混在更新が受理され、実WebSocket試験が失敗した。別の対照で読取りの存在フィルターを外すと、保存後に閉じたペインが返り、同じ試験が一つ前の照合で失敗した。操作の後で各ファイルを復元し、元のバイト列との一致を確認した。正の検証は復元後の固定版から再ビルドした。

```text
---- runtime::ws::graph::tests::positions_tests::graph_layout_save_preserves_live_input_and_orders_pane_removal stdout ----

thread 'runtime::ws::graph::tests::positions_tests::graph_layout_save_preserves_live_input_and_orders_pane_removal' (435606) panicked at crates/server/src/runtime/ws/graph/tests/positions_tests.rs:260:5:
assertion `left == right` failed
  left: Null
 right: "invalid_request"

---- runtime::ws::graph::tests::positions_tests::graph_layout_save_preserves_live_input_and_orders_pane_removal stdout ----

thread 'runtime::ws::graph::tests::positions_tests::graph_layout_save_preserves_live_input_and_orders_pane_removal' (432068) panicked at crates/server/src/runtime/ws/graph/tests/positions_tests.rs:247:5:
assertion `left == right` failed
  left: Object {"positions": Array [Object {"pane_id": String("3b161e06-7e3f-496d-bd08-30448265d451"), "x": Number(12.625), "y": Number(-34.25)}, Object {"pane_id": String("d4b0569f-40d5-4a2a-a47e-a23fc4bf844e"), "x": Number(55.0), "y": Number(1.0)}], "revision": Number(1)}
 right: Object {"positions": Array [Object {"pane_id": String("3b161e06-7e3f-496d-bd08-30448265d451"), "x": Number(12.625), "y": Number(-34.25)}], "revision": Number(1)}
```

## 固定版のビルドと実行

外部の固定作業ツリーで `aidev smoke` が終了コード0で通過した。ドメイン53件、通常WebSocket42件、別機器資格1件、配布Chromium21件、sodaとsodactlによる配布版の2シナリオの計119件。サーバー単体試験はデバッグ情報なし、配布版は通常のreleaseプロファイルでビルドした。固定ツリーでは事前に用意した同じロックファイルのNode依存をリンクした。pnpmの自動再インストールはリンク先を対象にできないと表示したが、Vueの型検査・ビルド、コミット済みのdistとの差分確認とChromiumの実行はすべて通過した。

配布ファイルのSHA-256は `soda` が `395fdb92a6e1fa66507e7d8e4a9f987c757485747e8450e909f21d50cf6711ec`、`sodactl` が `b0194e02e5345a05cf4ceb1a2d91afe7d06fd6490da4fd66550ee2434501d383`。

```text
ok graph positions: independent sockets, exact bounds, conflict, stopped pane, deleted pane, ordinary CLI
ok graph positions: restart keeps the exact fractional coordinates and excludes cleared and closed panes
smoke: pass (exit 0)
```
