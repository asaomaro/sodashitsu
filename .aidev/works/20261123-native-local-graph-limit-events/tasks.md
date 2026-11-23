# タスク · ローカル連携の自動上限に到達したことを配信する

- [x] T1。現在の設定と保存済みの最後の枠で上限に達したことを `Document` で照合し、実配送を消費するHubが完全・部分・結果不明の場合に通知を一回伝える。設定を変更・削除した線や返金の枠は伝えない。到達専用の64件broadcastを作り、通常管理資格で受信器を得る。独立点検対象。
      対象 `crates/{domain/src/graph_links*,server/src/runtime/panes/{graph_jobs.rs,graph_delivery.rs,hub.rs,mod.rs}}`。 [保存と実端末の調査](research.md#a2-現行rustの実端末と回数枠)。既存のDomain試験に枠変更、未達、削除、返金、再開と設定を加える。実行は `cargo test --locked -p sodashitsu-domain graph_links` と `cargo check --locked -p sodashitsu-server --lib`。
      依存: なし
      AC: AC1
- [x] T2。管理WebSocketの別登録、登録応答と解除、現在のID・期限と線のgate、欠落の配信後の終了を既存の共通処理に結線する。受信器作成後に成功応答を保留し、試験用の固定通知で応答と通知の順を確認する。別機器接続で拒否し、健康な接続と履歴購読を保つ。独立点検対象。
      対象 `crates/server/src/runtime/ws{.rs,/graph/runs.rs,/graph/tests.rs}` と `crates/server/src/runtime/bridge/service_tests/graph_links.rs`。 [管理購読の調査](research.md#a3-現行の管理購読と実機試験)。現在と異なるID、重複、通常読取りに加え、保留した受信器であふれを作り、新規登録と結果の別購読を実WSで照合する。実行は `cargo test --release --locked -p sodashitsu-server --lib graph_limit_watch` と実ブリッジの `cargo test --release --locked -p sodashitsu-server --lib active_terminal_bridge_actor_cannot_read_or_replace_local_graph_settings`。
      依存: T1
      AC: AC2, AC3
- [ ] T3。隔離した実PTYでトリガと承認通知を各上限1で動かす。二つの通常接続で実配送から発生した到達の回数と内容を照合し、本文・Enterと通常管理の履歴、消費後の上限を確認する。確定前の上限を抑止し、0バイト返金では通知0件、部分・確認消失では保存枠1と配送・到達各1件を確認する。通常再開・再起動、設定変更、出力直前の線削除・失効を試験し、既存の配送結果との共存を確かめる。
      対象 `crates/server/src/runtime/{ws/graph/tests.rs,agents/tests/owner_tests.rs}` と既存の実PTY試験用部品、`scripts/smoke_cli_graph_reads.py` の実バイナリフィクスチャ。 [実機試験の調査](research.md#a3-現行の管理購読と実機試験)。外部作業ツリーの `aidev smoke` で `cargo test --release --locked -p sodashitsu-server --lib graph_` を実行する。 `cargo build --release --locked -p sodashitsu-server --bin soda -p sodactl --bin sodactl` で固定候補をビルドし、`python3 scripts/smoke_cli_graph_reads.py <sodaの絶対パス> <sodactlの絶対パス>` で実機経路を確認する。予約だけで配信する変更と送出時のgateを抜く変更では、対象の実PTY・実WS試験が失敗することを確認する。
      依存: T1, T2
      AC: AC1, AC2, AC3
