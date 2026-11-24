# タスク · CLIからworktree分岐先への最初の知らせを選ぶ

- [x] T1。共有Rust管理クライアントへworktreeの明示選択と通知状態の照会を追加する。独立点検対象。
      AC: AC1, AC2, AC3
      対象: `crates/management-client/src/{lib.rs,agent_fork.rs,agent_fork/worktree.rs}`、既存TUI呼び出し
      検証: オプションの有無と開始要求の形、状態と理由を確認する。通知照会と応答はパスや本文を持たず、応答の操作・workspace・pane・runのUUIDが開始時の記録と異なる場合は拒否する。既存TUIからは未選択の形を送る。
- [x] T2。CLIの引数と既存の準備待機を通知へ接続し、準備の結果と分けて出力する。独立点検対象。
      AC: AC1, AC2, AC3
      対象: `crates/sodactl/src/agent_fork.rs`、`crates/sodactl/src/agent_fork/flow.rs`、コマンドのヘルプと単体試験
      依存: T1
      検証: オプションの組み合わせと重複を接続前に拒否し、既定と指定値の期限を確認する。同じソケットで準備後も通知を待ち、350ミリ秒と個別の読取り期限を全体の残り時間に収める。RPCの一時的な混雑だけを再照会し、容量による見送りは確定とする。準備成功では通知の各終端状態と見送り理由を人向け・JSONで表示して0、準備未確認では標準エラーに操作と作成先・子を残して非ゼロとする。
- [x] T3。固定配布のCLIで実Git・実PTY・通常管理を検証し、利用手順とレビューを記録する。
      AC: AC1, AC2, AC3, AC4
      対象: `scripts/smoke_agent_fork.py`、配布起動検証、ユーザー向けの `docs/server-runtime.md`
      依存: T2
      検証: 開始要求の明示選択と未選択の従来形式、許可待ち中と未選択時の本文・Enterが0バイト、許可解除後の選択時に本文とEnterの両方が届くことを観測する。準備後の遅延、切断、期限、再送0を確かめ、固定旧CLIと無効引数は開始0とする。
