# 検証 · ローカルグラフの空き升を現在の画面に渡す

固定製品コミット `6eccfeaece62591860a25478d7c2e171d51f4c19`。固定TypeScript `176b20258b2082fa92b70abebc07e08e3023caef` の `reconcile.ts` の二つのパスと、同じ版の `placeNode` に従う配置を照合した。

- AC1。最初の各ワークスペースを優先し、残りはタブと分割の葉の順に置いた。先に置けなかったペインを再評価し、最終的に点のない現行UUIDだけを返した。ドメインで端末とアプリの分割順を確認し、通常管理の実端末で構成、点と枠を対応付けた。既存の位置回帰では停止済みの端末も確認した。手動グループはGitのworktreeとして扱わない。枠を移す必要があるケースでは、同じ枠の相対位置とその各点の明示・自動の区分を保った。
- AC2。配布版の二つの独立した通常管理接続で、最初の自動位置、追加と明示位置の保持、削除・解除、線、改訂の競合、再起動前後の座標と囲いを照合した。確定した同じ構成を再取得しても改訂は増えなかった。既知の失敗で保存前のバイト列と改訂を保ち、書込み後の結果不明は未確認の候補を返さず次の取得でファイルから同じ改訂を復元した。
- AC3。候補計算と確定保存を別々に保留した状態で、実PTYの入力と描画・ACKを確認した。保存を待つ二つの接続は、確定後に同じ候補改訂を取得した。先行する配置とその後のペイン削除、認証なし、別機器の端末資格、計算中と物理応答時の失効、開始と計算後の期限切れ、応答サイズ超過を試した。配布版のCLIと既存位置保存も確認した。
- AC4。同じ固定コミットで通常の起動と固定試験を行った。通常入力が描画コミットとRPC応答のどちらを先に受信してもACKできるよう試験を修正し、対象の保留試験を8回続けて再実行した。

## 負の対照

確定前の明示位置を計算の入力から外すと、保存していた小数点が消えてドメインの試験が失敗した。別の対照では保存を待つ処理を外し、保存失敗のはずの応答が成功となった。どちらも固定作業ツリーのファイルを復元し、変更前のバイト列と一致させてから固定版を再ビルドした。

```text
---- graph_links::tests::computed_positions_and_manual_lines_share_one_durable_revision stdout ----

thread 'graph_links::tests::computed_positions_and_manual_lines_share_one_durable_revision' (567890) panicked at crates/domain/src/graph_links/tests.rs:1147:5:
assertion `left == right` failed
  left: {}
 right: {00000000-0000-0000-0000-000000000001: Point { x: 1000.625, y: 60.125 }}

---- runtime::ws::graph::tests::arrangement_tests::graph_arrangement_recovers_known_failure_and_reads_a_replaced_unknown_result stdout ----

thread 'runtime::ws::graph::tests::arrangement_tests::graph_arrangement_recovers_known_failure_and_reads_a_replaced_unknown_result' (571243) panicked at crates/server/src/runtime/ws/graph/tests/arrangement_tests.rs:228:5:
assertion `left == right` failed
  left: Null
 right: "unavailable"
```

## 固定版のビルドと実行

外部の固定作業ツリーで `aidev smoke` が終了コード0で通過した。ドメイン75件、通常管理WebSocket46件、別機器の端末資格1件、配布版4シナリオの計126件。サーバー単体はデバッグ情報なし、配布版は通常のreleaseプロファイルでビルドした。

```text
ok graph arrangement: two management connections, current panes, saved positions, PTY input and CLI
ok graph arrangement: restart retains automatic coordinates and frames without advancing revision
ok graph positions: independent sockets, exact bounds, conflict, stopped pane, deleted pane, ordinary CLI
ok graph positions: restart keeps the exact fractional coordinates and excludes cleared and closed panes
b6e1496779287e3329280e50637fbc9b248617709c9c11bb007022c521687093  /workspaces/sodashiitsu-rust/target/release/soda
67acf7e136fd17fe3defc1499273f23f2305ddc7caedd342b0ef6acc552b3f1a  /workspaces/sodashiitsu-rust/target/release/sodactl
smoke: pass (exit 0)
```

## 補足確認

同じ配布バイナリでNode SDKアプリを起動し、通常管理の応答から端末とアプリの自動座標を取得した。座標がないことを示す一覧は空で、再読取りで改訂と座標は一致した。

別の隔離起動で実PTY64個を持つ64ワークスペースを配置し、全枠間に新規の重なりがなく、12回の再読取りで改訂を保つことを確認した。この1回の計測では計算と保存を含む初回の取得往復は7.02 ms、再読取りの往復は中央値1.08 msだった。同じRustサーバープロセスのPSSを取得の前後に測り、39,253 KiBから39,573 KiBになった。

同じ配布版で、既存のChromium場面「停止・稼働・アプリと端末のキーボード所有」も通過した。
