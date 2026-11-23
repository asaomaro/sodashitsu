# タスク · エージェントのCLI読取り

- [ ] T1: 通常管理CLIに現在の対象を指定する3入口をつなぎ、応答の対象と失敗経路を確認する。独立点検対象。
      対象: `crates/sodactl/src/main.rs` と `agent_read.rs` / [A2](research.md#a2--現行の読取りapi)
      依存: なし
      AC: AC1, AC2
- [ ] T2: 実PTYと固定の報告・利用量、認証と対象交代を配布バイナリで観測し、利用手順を確認する。
      対象: `scripts/smoke_agent_observation_runtime.py`、`scripts/smoke_agent_copilot_usage.py`、`docs/sodactl.md` / [A3](research.md#a3--候補のcliと検証)
      依存: T1
      AC: AC1, AC2, AC3
