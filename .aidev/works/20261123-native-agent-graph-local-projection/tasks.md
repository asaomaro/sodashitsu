# タスク · グラフ用ローカルペインの読取り

- [ ] T1: Hubで保存順を維持した現在の構成と実行を観測し、子件数を既存トラッカーから得る。独立点検対象。
      対象: `crates/server/src/runtime/panes/{hub,graph}.rs`、`crates/protocol/src/{agent_report,subagent_report}.rs` / [A1](research.md#a1--固定のグラフの種別と構成) [A2](research.md#a2--rustの現行構成と報告)
      依存: なし
      AC: AC1, AC2
- [ ] T2: 通常管理WSへ読取りを結線し、SSH actorの拒否、引数、認証と公開上限を確認する。独立点検対象。
      対象: `crates/server/src/runtime/ws.rs`、`ws/graph.rs` / [A2](research.md#a2--rustの現行構成と報告)
      依存: T1
      AC: AC1, AC2
- [ ] T3: 配布サーバーの実PTYと管理WSで所属と保存順、担当、子の未取得と確定0、停止とrun交代を確認する。アプリの区別、64ペインの全件応答と65件目を拒む既存構成、未認証・SSH actor・物理出力前の認証失効は対象を絞った結合試験で確認する。
      対象: `scripts/smoke_agent_observation_runtime.py` と管理WSの試験 / [A3](research.md#a3--実行検証)
      依存: T1, T2
      AC: AC1, AC2, AC3
