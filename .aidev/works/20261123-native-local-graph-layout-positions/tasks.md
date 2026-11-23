# タスク · ローカルグラフの位置保存

- [x] T1。確定グラフの位置を型付けし、有限な小数、境界、ゼロ、件数と文書の上限を検査する。正規化した位置をペインUUID順で保存・投影する。パッチに位置の移動と解除を加え、現在の全ノードと端末の異なる集合を使う。重複、削除済みのID、指定外の位置、線との混在、一括拒否と配送予約の余白を試験する。位置の公開投影から閉じたペインを外す。独立点検対象。
      対象 `crates/domain/src/graph_links.rs` と `crates/domain/src/graph_links/{positions,tests}.rs`。 `cargo test --locked -p sodashitsu-domain graph_links`。 [保存と型](research.md#rustの位置と入口)
      依存: なし
      AC: AC1, AC2
- [ ] T2。既存Hubの現行改訂、保存、認可、通常入力に位置を結線する。現在の位置を読む `graph_layout_get` を加え、接続が通常管理かと読取り応答の有効性を確認する。現在の端末とアプリを位置に使い、線の対象は現行の端末を使う。保存の前後でペインを閉じる両順、失効した位置応答、競合と結果不明を確認する。未認証・失効済み・別機器役それぞれで位置の読取りと更新の拒否を確認し、通常管理の再読取りで位置と改訂を照合する。位置保存を保留中の通常PTY入力と、既存の物理配送が本文の後で位置を更新してもEnterまで届くことを確認する。独立点検対象。
      対象 `crates/server/src/runtime/{panes/mod.rs,panes/hub.rs,ws.rs,ws/graph.rs,ws/graph/tests.rs,ws/graph/tests/positions_tests.rs}` と既存のブリッジのグラフ試験。 `cargo test --locked -p sodashitsu-server --lib graph_layout` と既存グラフの回帰試験。 [確定順と応答](architecture.md#文書と確定順)
      依存: T1
      AC: AC1, AC2, AC3
- [ ] T3。固定コミットの配布Linuxサーバーと二つの通常管理接続で、小数位置の保存・更新・解除、終了済みのペイン、通常再起動、競合後の確定値を確認する。残るペインの小数座標を再起動の前後で照合し、解除と削除の両方で位置が再起動後も返らないことを確認する。既存の配布CLIで構成と線を読み、実Chromiumで既存のグラフの構成と線の編集を観測する。負の対照と固定外部の起動、独立最終レビューを記録する。
      対象 `scripts/{smoke,smoke_graph_positions.py}` と既存 `web/tests/{graph-links,graph-local}.spec.ts`。固定ツリーで `pnpm --dir web build` と `git diff --exit-code -- web/dist` を実行してから、配布アセットを含めて `cargo build --locked --release -p sodashitsu-server --bin soda -p sodactl --bin sodactl`、 `python3 scripts/smoke_graph_positions.py /absolute/path/to/soda /absolute/path/to/sodactl` と `SODA_SERVER_BIN=/absolute/path/to/soda SODA_TEST_SODACTL_BIN=/absolute/path/to/sodactl pnpm --dir web exec playwright test tests/graph-links.spec.ts tests/graph-local.spec.ts`、 `./scripts/aidev smoke`。存在確認を外す対照で削除済みIDの混在更新が通る誤り、投影の存在フィルターを外す対照で保存後に閉じたペインの旧位置の表示を検出する。 [検証方針](research.md#検証方針)
      依存: T2
      AC: AC1, AC2, AC3
