# タスク — 担当ペインのプロジェクト実行をMCPから利用する

- [x] T1: 有界なstdio JSON-RPCとMCP初期化を追加する。
  依存: なし
  AC: AC1
  対象: crates/sodactl/src/{work_mcp,main}.rs
  点検: 一行・ID・サイズ・初期化順、エラーのstdout、通知。
  検証: 名前とバージョン、ping、通知応答なし、過大行と重複キー、異なるJSON-RPC IDを相関する。
- [x] T2: remote_workの実行を既存ペイン経路へ結線する。
  依存: T1
  AC: AC2, AC3
  対象: crates/sodactl/src/{project_exec,project_transport,work_mcp,main}.rs、docs/operator-requests.md
  点検: 固定対象・相関・未送信と結果不明・逐次受付・明示停止。
  検証: 開始・照会・停止の入力型、未ログインペイン、未知応答と同一ID、失われた受付の自動再送なし、過大な結果の予算。
- [x] T3: 両SDKの担当ペインから実MCPとOpenSSHを確認する。
  依存: T2
  AC: AC1, AC2, AC3, AC4
  対象: scripts/smoke_machine_operator_project_exec_mcp.py、共用のPTY治具 smoke_machine_operator_project_exec_a.py、scripts/smoke
  点検: 横断点検に含める。
  検証: 実MCPサブプロセスで正常の受付、応答相関、通常ペインの開始拒否、別担当が元の実行IDを照会・停止できないこと、明示停止時の回収。開始応答を捨てる試験ではBの子の生存を示す印を観測し、試験が解放の印を作るまでBの子を待機させる。元の保持ログインと回線で新しい同一ペインのstdioを起動し、同じ実行IDで受付済みを観測してから解放し、正常終了と副作用一回を確認する。別の生存中の子は、SSH切断で自身の期限前に回収する。切断後も旧PTYでMCPの初期化を成功させ、新規開始が同じ実行ID付きの `not_sent` を返し、Bに今回の印が残らないことを確かめる。

- [x] T4: 不正な封筒でも読み取れたリクエストIDを対応づける。
  依存: T1, T2, T3
  AC: AC1
  対象: crates/sodactl/src/work_mcp.rs と work_mcp/tests.rs
  点検: 最終独立再レビューで確認する。
  検証: 不正なメソッド型と余分な封筒欄で有効なID付きの -32600、不正なIDで null、実行の呼び出しなし、後続の疎通を確認する。
