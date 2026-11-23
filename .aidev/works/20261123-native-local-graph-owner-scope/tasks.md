# タスク · 線と実行所有者

- [x] T1。現行のDomainビューから停止・線種・有効な端点に従い、観測する端末の集合を返す。同じ端点、消えた片端、停止のみ、監督だけを現行文書で照合する。独立点検対象。
      対象 `crates/domain/src/graph_links.rs` と単体試験。[既存の確定](research.md#a2--現行rustの確定点)
      依存: なし
      AC: AC1
- [x] T2。Hubの取得・確定・結果不明・閉鎖・run交代をT1の対象と結び付け、実行所有者でpane/runと有効世代を取得開始時と採用時に照合する。保存前と確定失敗では現在を保持し、確定後だけ新しい設定、結果不明では全無効・再読取り成功時に復旧する。不変な世代、短時間の無効化・再有効化、通常観測の保持を確認する。独立点検対象。
      対象 `crates/server/src/runtime/panes/{hub.rs,mod.rs,topology.rs,owner.rs,owner/observation.rs}` と `runtime/storage.rs`、新採取を受ける `crates/agent-observation/src/tracker.rs`。必要な試験用の内部観測は同じ所有者に限定。[現行所有者](research.md#a3--現行の観測所有者)
      依存: T1
      AC: AC1, AC2, AC3, AC4
- [ ] T3。隔離した実PTYを使い、通常の認証とGraph編集で有効世代、通常の観測と入力、採用直前に保留した実観測を通常認証の設定で無効化→有効化し、古い連携結果だけが採用されないこと、確定前の保存失敗による世代維持と、結果不明からの再取得、停止・run交代・閉鎖を確認する。保存済み起動と破損からの通常動作を、別の状態ディレクトリで確認する。
      対象は既存の `crates/server/src/runtime/bridge/service_tests/graph_links.rs` と `crates/server/src/runtime/agents/tests/owner_tests.rs` を使う。独立作業ツリーの `aidev smoke` でも `cargo test --locked -p sodashitsu-server --lib graph_links` と `cargo test --locked -p sodashitsu-server --lib owner_graph` を動かし、生出力は `test-result.md` に記録する。[実境界](research.md#a3--現行の観測所有者)
      依存: T2
      AC: AC1, AC2, AC3, AC4
