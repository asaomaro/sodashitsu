# タスク計画: 他の対象エンジンと別機器での分岐（T8.18.other-forks）

## タスク
- [x] T1: Server の `Role::TerminalClient` リモート fork 認可・所有権伝播、Web（`client.ts` / `AgentForkDialog.vue` / `PaneFrame.vue` / `agentFork.ts`）対応・`web/dist` 再ビルド・単体試験・`soda` ビルド
      AC: AC1, AC2
      対象: `crates/server/src/runtime/ws/history.rs`, `crates/server/src/runtime/ws/agent_fork.rs`, `crates/server/src/runtime/ws/agent_fork/readiness.rs`, `crates/server/src/runtime/panes/fork_child.rs`, `crates/server/src/runtime/panes/work_binding.rs`, `crates/server/src/runtime/panes/owner.rs`, `crates/server/src/runtime/agents/binding.rs`, `web/src/client.ts`, `web/adopted/packages/web/src/components/AgentForkDialog.vue`, `web/adopted/packages/web/src/components/PaneFrame.vue`, `web/adopted/packages/web/src/components/agentFork.ts`, `web/dist/`
      検証: `rustfmt --edition 2024 --check <変更 .rs>`, `CARGO_BUILD_JOBS=2 cargo test --release --locked -p sodashitsu-server --lib agent_fork`, `cd web && npm run build && npx vitest run`, `CARGO_BUILD_JOBS=2 cargo build --release --locked -p sodashitsu-server --bin soda`
- [x] T2: ローカル Copilot/Muse 分岐（同一ディレクトリ・worktree・最初の知らせ）および実 OpenSSH A↔B＋実 Chromium 採用版 Vue 別機器分岐 E2E スモークの実装と実行
      AC: AC3
      対象: `scripts/smoke_other_forks.py`
      検証: `python3 -m py_compile scripts/smoke_other_forks.py && env -u DISPLAY -u WAYLAND_DISPLAY timeout -k 5 240 /usr/bin/python3 scripts/smoke_other_forks.py`
- [ ] T3: 進捗台帳同期（`T8.18.other-forks` 受入・`T8.18` 完全受入）・標準スモーク・独立最終レビュー・マージ
      AC: AC4
      対象: `docs/migration/progress.json`, `docs/migration/progress.md`, `.aidev/works/20261115-native-sodashitsu/tasks.md`, `.aidev/works/20261215-native-other-forks/{decisions.md,test-result.md,review.md}`
      検証: `migration-progress.py --check --previous`, `env -u DISPLAY -u WAYLAND_DISPLAY ./scripts/aidev smoke`（17/17）, 独立最終レビュー（`FINDINGS: 0`）, `./scripts/aidev verify --strict`

## 変更箇所と検証の対応
| 変更箇所 | 壊れ得る利用操作 | 確認する試験 |
| --- | --- | --- |
| `crates/server/src/runtime/ws/{history.rs,agent_fork.rs,agent_fork/readiness.rs}`, `panes/fork_child.rs`, `agents/binding.rs` | ローカル／リモート fork の認可、非 `TerminalClient` 拒否、失効時の子ペイン生成・監視停止、`AgentUsage*` ローカル境界 | `cargo test --release --locked -p sodashitsu-server --lib agent_fork`, `scripts/smoke_other_forks.py`, `aidev smoke` |
| `web/src/client.ts`, `web/adopted/packages/web/src/components/AgentForkDialog.vue`, `web/dist/` | ローカル・リモートでの `AgentForkDialog` プレビュー・分岐実行・機器切替失効・フロント埋め込み配信 | `cd web && npm run build && npx vitest run`, `scripts/smoke_other_forks.py`, `aidev smoke` |
