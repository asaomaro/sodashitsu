# フックから通常の読み取りまで

- [sodactl のフック](../../../crates/sodactl/src/agent_hook.rs) は Linux のパイプを期限付きで読み、現在の実行の資格で必要なJSONだけを送る。通常のフックのstdout/stderrは空。
- [ペインの Hub](../../../crates/server/src/runtime/panes/hub.rs) は現在の実行と認証材を照合する。会話の開始・終了の状態はその実行が所有し、別会話の終了と旧runは現在の報告を変えない。
- [通常HTTPの参照](../../../crates/server/src/runtime/http/agents.rs) は通常ログインと現在のworkspace/pane/runを必要とする。別の要求が待っていても専用の4枠で処理を制限し、ログアウトや期限が確定した後は報告を返さない。
- [設定例](../../../docs/agent-reports.md) と [検証記録](test-result.md) を参照。二つの実PTYとRust CLIに両エンジンの公式形式を流し、報告、通常読取、別ペイン・旧run・ブリッジからの拒否を確認する。
