# タスク · ローカル結果を現在の管理接続へ配信

- [x] T1。履歴の採用を同じ結果の有限配信につなぐ。既存の履歴順、同時刻と巻戻り、64件のリング、満杯の購読と他の購読の独立、削除と状態不明のゲート閉鎖、復旧と継続した線のゲートを確認する。独立点検対象。
      対象 `crates/server/src/runtime/panes/{graph_history,graph_delivery,hub,mod}.rs`。[現在の履歴と構成](research.md#rustの現在の保存と配信先)。試験 `cargo test --locked -p sodashitsu-server --lib graph_history`。
      依存: なし
      AC: AC1, AC2, AC3
- [x] T2。Linuxの通常管理WSに購読・解除、記録順の配信と欠落通知を追加する。登録応答を先に受理する。同じ購読・正しい接続・現在の線でのみ同期書込みを行う。入力形、別機器の拒否、終了と遅延時の受信口の破棄を確認する。独立点検対象。
      対象 `runtime/ws.rs`、`runtime/ws/graph{.rs,/runs.rs}`、`runtime/ws/publication.rs`、`runtime/bridge/service_tests/graph_links.rs`。[購読と同期受理](architecture.md#購読の所有と送信の順序)。試験 `cargo test --locked -p sodashitsu-server --lib graph`。
      依存: T1
      AC: AC1, AC2, AC3
- [ ] T3。二つの通常管理購読・未購読・再購読を隔離して、実PTYの完了送信と承認の待機・見送りを確認する。実バイト、履歴との一致と採用順、登録応答の保留と先着、同じ接続の解除と再購読、切断後の別接続で新しく付くIDと旧接続に保留した結果の抑止、送信直前の線削除と認証失効を検証する。リングが溢れた購読は欠落通知1件で終了し、その間も健全な購読と通常のPTY入力が進むこと、欠落後に再購読して履歴を取得できることを確認する。通常の設定・入力の退行と、削除・欠落が検出される負の対照を確認する。
      対象 `runtime/ws/graph/tests.rs`、`runtime/ws/graph/runs.rs` の試験、必要なときは `runtime/test_graph_pty.rs` と `panes/{mod,hub}.rs` の隔離試験の計測口。[既存の実PTY試験](research.md#実装と検証の入口)。試験 `cargo test --locked -p sodashitsu-server --lib graph` と `--lib runtime::agents::tests::owner_tests`。
      依存: T1, T2
      AC: AC1, AC2, AC3, AC4
