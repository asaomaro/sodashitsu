# タスク · 連携グラフの位置を手動で動かす

- [x] T1。明示・自動の現在座標を共用し、希望点と確定改訂の型、現在の一意な完全UUID、補正後に既存のグラフパッチとして適用する位置操作を作る。直接パッチの新規・拡大の重なりを組ごとに拒む。現在の重なりを保つ場合と縮小、閉じたID、古い改訂、同じIDの重複、許容候補なし、無修正の小数、共通の平行移動を実測の基準版と照合する。線を混ぜた失敗と明示・自動の区分を試す。独立点検対象。
      対象 `crates/domain/src/{graph_links.rs,graph_links/{arrangement,movement,tests}.rs}`。 `cargo test --locked -p sodashitsu-domain --lib graph_links`。 [固定版の配置](research.md#固定版の配置を実行した結果)
      依存: なし
      AC: AC1, AC2, AC3
- [x] T2。通常管理WSに現在の位置の一括移動を結線し、生のパッチの位置検査を迂回できないようにする。候補の計算をHub外で行い、保存と結果不明、期限、別接続と資格失効、応答の量と現在の構成を既存順で扱う。保留中の通常PTY入力、同じ改訂の二接続、確定前のエラーと保存後の結果不明からの取得を試す。候補計算を止めている間に期限を過ぎれば、座標と改訂を変えずエラーを返す。保存受理後に資格を失えば当該物理接続への確定応答は抑止し、現在の別接続から確定した座標と改訂を確認する。既存の線の表現を保つ。独立点検対象。
      対象 `crates/server/src/runtime/{mod.rs,panes/{hub,mod}.rs,ws.rs,ws/graph.rs,ws/graph/tests.rs,ws/graph/tests/{arrangement_tests,manual_placement_tests,positions_tests}.rs,bridge/service_tests/graph_links.rs}` と必要な既存の試験制御。 `cargo test --locked -p sodashitsu-server --lib graph_manual_placement`、 `runtime::ws::graph::tests` と `runtime::bridge::service_tests::graph_links`。 [現在の確定順](architecture.md#既存処理の境界)
      依存: T1
      AC: AC1, AC2, AC3, AC4
- [x] T3。固定配布Linux版の二つの通常管理接続と実PTY・CLIで、直接指定の重なりと補正、相対位置、古い改訂、現在の別接続・通常再起動を確認する。自動点を既存配置から外す負の対照と直接指定の位置検査を外す負の対照を検出する。ファイルを復元し固定外部で再ビルドする。 `aidev smoke` と独立最終レビューを記録する。
      対象 `scripts/{smoke,smoke_graph_manual_placement.py,smoke_graph_positions.py}` とこの作業の記録。 `./scripts/smoke --graph-manual-placement`、 `--graph-arrangement`、 `--graph-positions`、 `./scripts/aidev smoke`。 [回帰の論点](research.md#位置検査を入れるときの回帰)
      依存: T2
      AC: AC1, AC2, AC3, AC4

- [x] T4。独立レビューで指摘された復帰候補の要求順、現行構成で未配置を残した移動の確定、管理WSの64件上限を修正する。固定版の失敗を再現し、同じ構成の再読取り、手動移動が生んだ空き、保存の明示・自動の区分、単一の改訂、通常管理接続で長い小数を含む64件の一括確定を確かめる。独立点検対象。
      AC: AC1, AC2, AC4
      依存: T1, T2, T3
      対象: crates/domain/src/graph_layout/{drop,tests}.rs、crates/domain/src/graph_links/{arrangement,movement,tests}.rs、crates/server/src/runtime/{ws.rs,ws/graph.rs,ws/graph/tests/manual_placement_tests.rs}、scripts/smoke_graph_manual_placement.py
