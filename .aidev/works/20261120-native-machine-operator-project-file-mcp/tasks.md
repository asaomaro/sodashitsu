# タスク — 担当ペインのMCPから固定プロジェクトのファイルを読む

- [x] T1: 本文・一覧・検索の応答とB由来の拒否を現在のペイン認可で公開する。
  依存: なし
  AC: AC2
  対象: crates/server/src/runtime/{pane_invocation,operator_requests}/project_read.rs、operator_requests.rs、machines/scope/tests/machine_launch
  点検: 実行時の保持ログインと回線、書き込み済み量に応じた応答、認可失効と中継枠。
  検証: 実Bの本文と拒否を別々に作り、Aの最初のペイン書き込みの直前でログアウトする。両方ともBのデータが届かず、内容なしの stale_pane を受け取る。失効の前はそれぞれ元の本文とB由来の拒否を受け取れる。実ペインへの先頭1バイトだけを送った時点で停止する別の試験では、失効後に接続が閉じ、残りのBのバイトや stale_pane の行が追加されず、クライアントが不完全な行を拒否することを確認する。
- [x] T2: 同梱MCPの本文・一覧・検索を既存ファイルCLIの一件の転送に結線する。
  依存: T1
  AC: AC1, AC2
  対象: crates/sodactl/src/{project_read,work_mcp}.rs、crates/sodactl/src/work_mcp/、docs/operator-requests.md
  点検: 既定値、型、不正な変更・対象・親パスを拒否、JSON-RPC IDと結果相関、検索の予算。
  検証: 設計の正常・不正引数とisErrorを確認する。既存の読取・一覧・検索の応答型を一件で返し、上限付近の検索結果を再エンコードできる。TCP等への代替接続を行わない。
- [x] T3: 両SDKの実PTY・SSHで固定Bの結果と旧ペインの拒否を確認する。
  依存: T2
  AC: AC1, AC2, AC3
  対象: scripts/smoke_machine_operator_project_exec_mcp.py と共用の実PTY治具 smoke_machine_operator_project_exec_a.py
  点検: 横断点検に含める。
  検証: AとBの固定PJに同名異内容を置き、Bの隣接ディレクトリの識別ファイルを作る。両SDKのMCPの全文・一覧・検索を同じBへのCLI結果と比較し、境界外と検索の隣接除外を確認する。通常PTY、SSH切断後も初期化できる旧PTYの同じリクエストIDで拒否を確認する。既存MCP開始・照会・停止の実試験も維持する。
