# 調査 — エンジン起動時のMCP登録

Aの起動は `crates/server/src/runtime/operator_requests/machine.rs` の専用準備から `InitialLaunch::machine_instruction` を呼ぶ。一般の起動は同じ基盤の `InitialLaunch::interactive` 等を使う。ペイン子には `runtime/panes/hub.rs` の `run_environment` から `protocol/pane_invocation.rs` の四つの既存変数が渡される。同梱CLIは前工程でこの環境と元の担当資格を使う。 [起動の実装](../../../crates/server/src/runtime/operator_requests/machine.rs) [ペインの環境](../../../crates/server/src/runtime/panes/hub.rs) [MCPの受け入れ](../20261120-native-machine-operator-project-file-mcp/test-result.md)

Codex 0.166.0の `-c mcp_servers.<name>=...` はTOMLのインラインテーブルを読み、`env_vars` で指定された変数をstdioの子へ渡した。隔離したApp Serverの `mcpServerStatus/list` で実際の子の初期化と実行中の環境を確認した。インラインテーブルは同名のユーザー設定を置換せず、既存のHTTPの `url` と新しいstdioの `command` を混ぜると設定エラーになった。CLIヘルプの `--no-daemon` は、既存の共有バックグラウンドサーバーから独立する指定。 [Codex MCP](https://learn.chatgpt.com/docs/extend/mcp?surface=cli) [設定項目](https://learn.chatgpt.com/docs/config-file/config-reference)

Claude Code 2.1.319を私用HOME、隔離した変数とループバックの応答器で実行し、`--mcp-config` のインラインJSON中の `${VARIABLE}` がstdioの子の環境に展開されることを確認した。`claude mcp list` はこの起動時設定を表示しなかったため、実際にMCPプロセスが環境を取得し初期化する試験を使用する。 [Claude CLI](https://code.claude.com/docs/en/cli-reference) [MCPの設定と変数展開](https://code.claude.com/docs/en/mcp)

実エンジンと同梱sodactlを接続すると、Claudeは初期化とtools/listに成功した後、現在のremote_workを除外した。私用ループバック先の要求にツールがなく、デバッグログは root の oneOf を理由として表示した。Codexの同じMCPはApp Serverの一覧で検出できた。実エンジンがツールを提示するため、ルートを共有の object/properties 形式にして、操作ごとの認可と引数チェックは既存の型で行う。 [Claudeのツール定義](https://platform.claude.com/docs/en/agents-and-tools/tool-use/define-tools)

実sodactlのtools/list出力を試験中だけ中継し、ルートを一つの object に変えた比較では、Claudeのループバック要求に remote_work が載った。Codexも同じルート構造でツールを検出した。製品コードは調査中に変更していない。

## 配布用の実機試験

Linuxで release の soda・sodactl と extension SDK の operator_request example を用意する。システムOpenSSH、Python 3.11以降の tomllib と Paramiko、Node.js を使い、SODA_TEST_CODEX と SODA_TEST_CLAUDE に両エンジンの絶対パスを指定する。

    python3 scripts/smoke_machine_operator_engine_mcp.py --require-engines SODA RUST_SDK_EXAMPLE NODE SODACTL

SODA などの四項目を各実行ファイルのパスに置き換える。--require-engines を付けると両方の実エンジンを必須にする。通常の scripts/smoke --machine-operator では試験機にない実エンジンを JSON の real_engine_equipment_skipped に示し、4組の実PTY・実OpenSSHの検証は実行する。
