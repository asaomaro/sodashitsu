# 調査 — 担当ペインのMCPから固定プロジェクトのファイルを読む

- `project_read.rs` は既存CLIの本文・一覧・検索を同じローカルの担当ペインへ送る。本文の応答を要求したパス、一覧を相対ディレクトリ、検索をパス・モード・検索語・大文字の条件に照合する。 [CLIの処理](../../../crates/sodactl/src/project_read.rs)
- 本文の返却予算は416 KiB、検索は1,200 KiB。JSONをテキスト結果に格納すると引用符とバックスラッシュが増える。3 MiBは検索の最悪二倍と囲みを収める。入出力は一件ずつ処理し、結果の上限の既定値を無制限に広げる理由はない。 [本文の予算](../../../crates/protocol/src/pane_invocation/project_read.rs) [検索の予算](../../../crates/workspace-files/src/operator_search.rs)
- ペインからの実行を公開する経路は、実行結果の公開時に保持ログイン、固定回線と期限、runのゲートを保持できる。ファイルの読み取り経路でもこの公開条件を共有する。 [実行側の公開関数](../../../crates/server/src/runtime/operator_requests/project_read.rs) [ペインの公開処理](../../../crates/server/src/runtime/pane_invocation/project_read.rs)
- RustとNode.jsの実担当PTY、通常ペインおよび物理切断の再現を行うMCP試験が既にある。fixtureのBにだけあるファイルを足し、CLI同等の結果と旧ペインの拒否を比較できる。 [MCPの実OpenSSH](../../../scripts/smoke_machine_operator_project_exec_mcp.py)

## 実装アンカー

- Aの公開判定とCLI共有入口は `crates/server/src/runtime/{operator_requests,pane_invocation}/project_read.rs` と `crates/sodactl/src/project_read.rs`。
- MCPの型と検証は `crates/sodactl/src/work_mcp/{tool,tests}.rs` と `crates/sodactl/src/work_mcp.rs`。
- 隔離試験は `scripts/smoke_machine_operator_project_exec_mcp.py` と既存の `scripts/smoke_machine_operator_project_read.py`。
