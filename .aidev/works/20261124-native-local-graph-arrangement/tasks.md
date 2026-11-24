# タスク · ローカルグラフの空き升を現在の画面に渡す

- [x] T1。検査済みの現在構成をworkspaceとタブの並びおよび分割の葉から配置用の構成に写す。現在ノードの既存位置から、枠ごとの1点と次に残る点を既存の `place_node` で順に補う。枠を移す必要がある場合は対応する現行ノードに同じ移動量を適用する。先頭の初回を未解決にして後のパスで置ける場合に座標を得ること、最終的に空きがなかったペイン、古いID、変更なし、停止端末・アプリ、手動グループ、分割の並びを確認する。独立点検対象。
      対象 `crates/domain/src/{graph_layout.rs,graph_layout/arrangement.rs,graph_layout/tests.rs}`。 `cargo test --locked -p sodashitsu-domain --lib graph_layout`。 [固定版の配置](research.md#既存の挙動)
      依存: なし
      AC: AC1, AC4
- [x] T2。現行グラフ文書の明示・自動の座標を型付けし、両方と線が同じ改訂として保存される後段を作る。現在IDへの投影、削除と解除、既存の明示位置の優先と区分を保つ移動、同一内容での改訂不変、合計件数・同じペインUUIDが明示と自動の両方にある文書の拒否・各列内の重複、サイズと予約の余白を確認する。再評価で座標を得たノードは最終unplacedに残さない。独立点検対象。
      対象 `crates/domain/src/{graph_links.rs,graph_links/{positions,arrangement,tests}.rs}`。 `cargo test --locked -p sodashitsu-domain --lib graph_links`。 [配置と確定](design.md#確定と失敗の境界)
      依存: T1
      AC: AC1, AC2, AC4
- [x] T3。通常管理WSの引数なし `graph_arrangement_get` を既存のHub・受付期限・失効・確定保存に結線する。現在構成と配置を同じ応答で返し、上限検査は採用前。CPU計算と保存を待つ間の実PTY入力、先に配置か構成削除か、保存保留中の別接続が未確定の座標・改訂を返さず成功後に同じ確定値を返すこと、既知の失敗と置換後の結果不明、応答の失効、別機器端末資格を試す。応答上限を超えた候補はエラーにし、その後の通常管理読取りで改訂が増えていないことを確認する。期限を外れた前準備でも採用しない。通常の線・配送の回帰も確認する。独立点検対象。
      対象 `crates/server/src/runtime/{panes/{hub,mod,graph}.rs,storage.rs,ws.rs,ws/graph.rs,ws/graph/tests.rs,ws/graph/tests/{arrangement_tests,positions_tests}.rs,bridge/service_tests/graph_links.rs}` と必要な既存試験。 `cargo test --locked -p sodashitsu-server --lib graph_arrangement`、 `runtime::ws::graph::tests`、 `runtime::bridge::service_tests::graph_links` の各フィルター。 [CPUと確定](architecture.md#cpu計算と確定順)
      依存: T2
      AC: AC1, AC2, AC3, AC4
- [x] T4。固定外部の配布Linux版と正常な二接続で、初期配置、確定位置の再取得と再起動、座標を指定した後の追加、削除と解除、普通のPTY入力、従来のCLIと線を確認する。明示位置を候補から外す対照、書き込みを待たず配置を公開する対照で失敗を検出する。各変更を復元して一致を確かめ、固定版で再ビルドし `aidev smoke` と独立最終レビューに進む。
      対象 `scripts/{smoke,smoke_graph_arrangement.py}` と検証記録。固定外部で `cargo build --release --locked -p sodashitsu-server --bin soda -p sodactl --bin sodactl`、 `./scripts/smoke --graph-arrangement` と `./scripts/aidev smoke`。 [固定検証](design.md#固定検証)
      依存: T3
      AC: AC1, AC2, AC3, AC4
