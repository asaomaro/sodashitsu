# タスク · ローカル監督役へ配下を知らせる

- [x] T1。現在の線から監督役ごとの配下ペインID・線ID・停止を得る。表示する配下は順序を安定させ、UTF-8の単行化と16 KiBの予算、残り件数の表示を使う。現行コマンドの案内を付す。グループ抽出と予算境界は独立点検対象。
      対象 `crates/domain/src/graph_links.rs` の `View`、`crates/domain/src/graph_links/{message,supervision,tests}.rs`。 `cargo test --locked -p sodashitsu-domain graph_links`。 [Viewと文面](research.md#実装アンカー)
      依存: なし
      AC: AC1, AC2
- [x] T2。Hubにグループの構成、発火期限、共通ゲートを結線する。新規と復元、配下の集約、全体・全線・部分停止、線の置換、削除で権限を更新する。現在のグラフ観測を共有し、保留中だけ監督役を観測対象に入れる。トリガ観測の対象、順序、有界性、通常のPTYと管理処理を確認する。独立点検対象。
      対象 `crates/server/src/runtime/panes/{hub,graph_delivery,graph_sampling,topology}.rs`、`graph_delivery/supervision.rs`。 `cargo test --locked -p sodashitsu-server --lib supervision` と既存 `graph_sampling`。 [構成と観測](architecture.md#構成と観測)
      依存: T1
      AC: AC1, AC2
- [x] T3。既存の一件のグラフ配送と宛先の使用中管理の中で、監督の案内を現在の所有者に送る。確定グループと宛先のゲート、前面と出力の実証、通常入力との直列化、本文とEnterの実結果、保留の再試行と履歴をつなぐ。上限の予約は現行トリガ・承認で使う。作業中・停止中の先行グループがあっても、同じ回に後続の配送可能なグループを選び、共有枠が空いたときに残りを再評価することを試験する。試行中の構成変更、確定0バイトの再試行、部分と不明、他の配送の上限を確かめる。実PTYで本文を受け取った後の一時停止では送信キーが0バイトと確認する。別の試験では本文の後で配下を差し替え、残った元の線だけに部分結果が付き、新しい線は次の現在配送まで空と確認する。独立点検対象。
      対象 `crates/server/src/runtime/panes/{graph_jobs,owner,graph_delivery}.rs`、`graph_delivery/authority.rs`、`../agents/binding.rs`、同モジュール入口、実PTY試験の入口 `crates/server/src/runtime/ws/graph/tests.rs` と同 `tests/supervision_tests.rs`。 `cargo test --locked -p sodashitsu-server --lib supervision` および `runtime::ws::graph::tests`。 [配送と終了](architecture.md#配送と終了)
      依存: T2
      AC: AC1, AC2, AC3
- [x] T4。配布Linuxサーバー・CLIと監督役の実PTYで、構成の短時間更新、待機と停止、通常再起動、古い前面、手動入力、現在の履歴を確認する。実際の本文とEnter、復元後の0バイト、再起動後に変更した一件、結果不明の再送抑止を対応付ける。負の対照と固定外部の起動、独立最終レビューを記録する。
      対象 `scripts/{smoke,smoke_supervision_notice.py}` と `docs/sodactl.md`。固定コミットの外部作業ツリーで `cargo build --locked --release -p sodashitsu-server --bin soda -p sodactl --bin sodactl` を実行する。 `./scripts/aidev smoke` で `python3 scripts/smoke_supervision_notice.py /absolute/path/to/soda /absolute/path/to/sodactl` を含む検証を回す。構成の書込みゲートを外す対照で停止後の禁止入力、起動時の基準を外す対照で同じ構成による禁止再送を検出する。 [検証方針](research.md#検証方針)
      依存: T3
      AC: AC1, AC2, AC3
