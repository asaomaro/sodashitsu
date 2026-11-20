# 調査 — 担当ペインの実行をMCPに結線する

- MCP stdioはUTF-8 JSON-RPC一文書ごとに改行し、通常出力にはそのフレームだけを書く。子プロセスとしての起動や必要に応じたstderrの扱いは標準トランスポートに従う。 [MCP stdio](https://modelcontextprotocol.io/specification/2025-11-25/basic/transports)
- 初期化は `initialize` に検証済みのバージョンを返し、クライアントの `notifications/initialized` を経て通常の操作を受理する。疎通は `ping`、公開機能は `tools` を宣言する。 [MCP lifecycle](https://modelcontextprotocol.io/specification/2025-11-25/basic/lifecycle) [MCP tools](https://modelcontextprotocol.io/specification/2025-11-25/server/tools)
- MCPの中断はJSON-RPCの進行中リクエストを対象とする。一定時間で終わる受付の取消と、Bで受付が確定した独立の実行の停止は、別の型で明記する。前者の通知を、別の既存IDに対する停止に変換しない。 [MCP cancellation](https://modelcontextprotocol.io/specification/2025-11-25/basic/utilities/cancellation)
- 現行の `project_transport` はUnixソケット、ペイン資格、EUID、応答相関、個別の期限をまとめる。 `project_exec` のクライアントをstdioの呼び出しと共有できる。Aの元依頼認可とBの固定PJ実行は既存経路から変えない。
- 旧実装では協働ツールの名前が `remote_work` で、MCPの設定はCodex・Claude起動機能で別々に組み立てていた。この名前を機能の接点にし、Rust版のMCP入口は実装済みのアクションだけを公開する。旧Nodeのレコードやリダイレクトは必要ない。

## 実装アンカー

- stdioの入力は `crates/extension-host/src/lines.rs`。同じバイトバッファで一行ずつ処理できる。
- 入力・出力のJSON予算は `crates/protocol/src/json.rs`。重複キー・深さ・サイズ制限と、出力時の有界バッファがある。
- ペインのCLI処理は `crates/sodactl/src/project_exec.rs` と `project_transport.rs`。
- 隔離したRust/Node.jsのSDKと4つの実PTYは `scripts/smoke_machine_operator_project_exec_a.py`。PTY内の子プロセスのstdioを利用できるようにして、別ペインや実際の切断を検証する。
