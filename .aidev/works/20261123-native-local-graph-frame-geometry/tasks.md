# タスク · ローカルグラフの囲いと置き場所の計算

- [x] T1。現在のペインと所属、点、囲いの型を用意する。固定版のメンバー・親の外接と、組ごとの重なり面積・増分を計算する。既存の座標の上限を共有し、最上位と兄弟の比較、空、所属外の位置、接辺、既存の重なりの拡大と縮小を確認する。独立点検対象。
      対象 `crates/domain/src/{lib.rs,graph_links/positions.rs,graph_layout.rs,graph_layout/tests.rs}`。 `cargo test --locked -p sodashitsu-domain --lib graph_layout`。 [矩形と重なり](research.md#矩形と重なり)
      依存: なし
      AC: AC1, AC3, AC4
- [x] T2。固定版の最初の配置、升の優先順、重なりを増やさない候補、空きがない時の囲いの移動を移す。軸ごとの辺候補の絞り込み・組合せ後の整列をT3と共用できる形で置く。探索の点が範囲外の候補、探索点が範囲内でも移動対象のいずれかが保存範囲外の候補を採用しない。全候補を使い切った場合の結果を確認する。固定版の5点、同一メンバーの重なりなし、空きが無い場合の平行移動、既存の点の維持と受け入れ不能を確認する。独立点検対象。
      対象 `crates/domain/src/graph_layout/{candidates,placement,tests}.rs` と親の公開入口。 `cargo test --locked -p sodashitsu-domain --lib graph_layout`。 [空き升と移動](research.md#空き升と移動)
      依存: T1
      AC: AC1, AC2, AC4
- [x] T3。固定版の `resolveDrop` を移す。現行と希望位置の重なり面積を比較して、必要な場合にだけ動かす囲いと他の辺から補正する。希望位置の相対関係を同じ移動量で保つ。最初の希望が通る場合、親内の兄弟、離隔順と同距離順、補正候補の境界、配置に含まれない対象を固定例と比較する。重なりがなくても、非有限または保存範囲外の希望一点を含む要求を一括で拒否することを確かめる。独立点検対象。
      対象 `crates/domain/src/graph_layout/{drop,tests}.rs` と親の公開入口。 `cargo test --locked -p sodashitsu-domain --lib graph_layout`。 [基準版の値](research.md#基準版の実行例)
      依存: T2
      AC: AC1, AC3, AC4
- [ ] T4。固定外部作業ツリーでドメイン試験と通常起動を走らせる。重なりの増分を除いた配置、共通補正量を一部の点に適用しない配置の負の対照で試験の失敗を観測する。両方を復元し一致を確認してから固定版で再検証する。横断点検と独立最終レビューを記録する。
      対象 `crates/domain/src/graph_layout/tests.rs` とこの作業の試験記録。 `cargo test --locked -p sodashitsu-domain --lib`、外部 `./scripts/aidev smoke`。 [検証論点](design.md#検証)
      依存: T2, T3
      AC: AC1, AC2, AC3, AC4
