# タスク · ローカルの承認待ち通知

- [x] T1。現在の線と発火種別の照合、通知の文面と、使用枠の保存候補を計算するDomainの処理を実装する。承認待ちトリガと通知モードの本文を作り、呼び名の制御・改行、Unicodeと上限、未対応の規則や異なる端点の拒否を確認する。独立点検対象。
      対象 `crates/domain/src/graph_links{.rs,/trigger.rs,/message.rs}`。[文面と判定](research.md#a1-固定の発火と文面)。試験は `cargo test --locked -p sodashitsu-domain graph_links`。
      依存: なし
      AC: AC1, AC2, AC3
- [x] T2。元の実画面と保留した出力改訂の資格を、現在の承認番号と両端の物理書込みへ繋ぐ。出力読取りの順序と未読状態、出力ロックが混んでいる場合の拒否、現在の担当、本文後の変化と先の通常入力に影響しないことを確認する。独立点検対象。
      対象 `crates/pty/src/linux`、`runtime/panes/{owner,graph_delivery/authority}.rs` と既存の入力経路。[現在の所有者](research.md#a2-現在の所有者と発火決定)。試験は `cargo test --locked -p sodashitsu-pty --features process output_stamp` とサーバーの `--lib graph`。
      依存: T1
      AC: AC2, AC4
- [ ] T3。有効な線の採取、初回の基準、承認1秒の期限、待機中の解消と新しいラウンド、T1の枠の候補を既存のHubの開始順で確定保存し、必要時に返却する。本文・Enter、履歴を組み込む。完了線と異なるモードの現在の動きを確認する。独立点検対象。
      対象 `runtime/panes/{graph_delivery,graph_jobs,hub}.rs` と `View::observation_panes`。[配送とUI](research.md#a3-現在の配送とui)。試験は `cargo test --locked -p sodashitsu-server --lib graph`。
      依存: T1, T2
      AC: AC1, AC2, AC3
- [ ] T4。管理WSと隔離Codexの実PTYで、1秒前の解消では書込みなし、次のラウンドに承認待ちトリガのテンプレート・通知の固定文と両方のEnterを一回確認する。作業中の先、担当交代と起動時の基準を照合する。候補が準備された時点で本文の前を待たせ、元のPTYに解消後の印を出して現在画面で見てから本文側の検査を進める。本文後も同じ順番で解消し、Enterなし・部分1件・枠の保持を確認する。未書込みが確定した場合は枠の返却、書込み結果が不明なら枠の保持と履歴1件を確認する。どちらも同じラウンドを再観測して再試行が発生しないことを確かめる。完了線と手動入力も固定候補で確認する。
      対象 `runtime/ws/graph/tests.rs`、`runtime/agents/tests/owner_tests.rs`、隔離PTYと観測器。[実機経路](research.md#a4-検証)。試験は `cargo test --locked -p sodashitsu-server --lib graph` と `--lib runtime::agents::tests::owner_tests`。
      依存: T1, T2, T3
      AC: AC1, AC2, AC3, AC4
