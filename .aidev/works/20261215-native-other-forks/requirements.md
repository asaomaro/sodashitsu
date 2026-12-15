# 要件定義: 他の対象エンジンと別機器での分岐（T8.18.other-forks）

## 目的
`T8.18`（エージェントのforkと連携グラフ）の最後の残りマイルストーン `T8.18.other-forks`（「他の対象エンジンと別機器での分岐」）について、ローカルで既に実装済みの他エンジン分岐（`codex` / `muse` / `copilot`：同一ディレクトリ・worktree・最初の知らせ）および SSH 経由で接続した別機器（`Role::TerminalClient`）での分岐（Server WS・ForkSource/ForkReader 所有権検証・`web/src/client.ts`・採用版 Vue `AgentForkDialog.vue`）を接続し、実 PTY・実 OpenSSH A↔B・実 Chromium 採用版 Vue で E2E 検証して受入する。これにより `T8.18`（11/11）を完全受入とする。

## 対象範囲
- マイルストーン: `T8.18.other-forks`（`docs/migration/progress.json`、重み `1/11` → `T8.18` 11/11 完全受入）
- 対象コード:
  - Server:
    - `crates/server/src/runtime/ws/history.rs`: 6 つの `AgentFork*` メソッド（`AgentForkPreview`, `AgentForkWorktreePreview`, `AgentForkStart`, `AgentForkWorktreeStart`, `AgentForkStatus`, `AgentForkNoticeStatus`）について、ローカル管理セッションに加えて `Role::TerminalClient` SSH ブリッジ接続（`actor.role() == Role::TerminalClient`・`connection.belongs_to(&shared.clients)`・`actor.secret()` のセッション一致）を許可する。`AgentUsageAccounts` / `AgentUsageInsights` / `AgentUsageAccountCost` は従来通りローカル専用を維持し、`Role::TerminalClient` 以外のブリッジロール（例: `Role::GraphAgent`）は拒否する。
    - `crates/server/src/runtime/ws/agent_fork.rs`, `crates/server/src/runtime/ws/agent_fork/readiness.rs`, `crates/server/src/runtime/panes/fork_child.rs`, `crates/server/src/runtime/agents/binding.rs`: `actor` / `WeakActor` を `conversation_scope`、`ForkSource`（`create_fork_child`・`with_current`・`ForkWrite::with_current`）、`fork_reader` / `fork_input_reader` / `ForkReader` へ伝播し、SSH 接続失効時や非所有セッションを fail-closed で拒否する。
  - Web（採用版 Vue + クライアント）:
    - `web/src/client.ts`: `summaryConnection()` に `realmGeneration` と `connection` 同一性チェックを追加し、`readForkPreview`, `currentForkChild`, `forkControl` を `localManagementConnection()` から `summaryConnection()` へ切替え、`currentForkChild` の HTTP 読取りにもリモート時 `machineJSON` パーサを適用する。
    - `web/adopted/packages/web/src/components/AgentForkDialog.vue`, `PaneFrame.vue`, `agentFork.ts`: リモート機器選択時でも `pane.agentSession` に基づきヘッダ・コンテキストメニューから `AgentForkDialog` を開けるようにし、`AgentForkDialog.vue` は `machines.selectedId !== LOCAL_MACHINE_ID` の一律拒否を外して選択中 `machine` と `native.client.summaryConnection()` を捕捉して切替・失効を監視する。
    - `web/dist/` 再ビルド（`npm run build`）。
- 検証:
  - Server 単体試験（`agent_fork` / `copilot_fork` / `muse_msp` / `bridge` のリモート `TerminalClient` 許可・非 `TerminalClient` 拒否・失効拒否）
  - Web 単体試験（`web` Vitest の fork 関連テスト）
  - 実 PTY＋実 OpenSSH A↔B＋実 Chromium 採用版 Vue による E2E スモーク（`scripts/smoke_other_forks.py`）
- 非対象:
  - 旧 Node 版 API・互換層・初回移行コードの追加
  - `AgentUsage*` のリモート解放（ローカル専用境界を維持）

## 受入基準
- [ ] AC1: Server 側の `Role::TerminalClient` リモート fork 許可と所有権・失効境界 —
  1. `AgentForkPreview` / `AgentForkWorktreePreview` / `AgentForkStart` / `AgentForkWorktreeStart` / `AgentForkStatus` / `AgentForkNoticeStatus` がローカル通常セッションおよび正当な `Role::TerminalClient` SSH ブリッジ接続から受理されること。
  2. `Role::TerminalClient` 以外のブリッジ接続（例: `Role::GraphAgent`）、他セッション、または失効した `actor` / 接続からの `AgentFork*`・子ペイン生成・`ForkReader` 監視は fail-closed（`Unauthorized` / 停止）となること。`AgentUsageAccounts` / `AgentUsageInsights` / `AgentUsageAccountCost` は引き続きローカル専用であること。
- [ ] AC2: 採用版 Vue（`AgentForkDialog.vue`）と `web/src/client.ts` の選択中リモート機器 fork 対応 —
  1. `web/src/client.ts` の `forkControl` / `readForkPreview` / `currentForkChild` と `AgentForkDialog.vue` がローカル・選択中リモート機器の双方で動作し、機器切替・再接続時は stale 判定で安全に失効すること。
  2. `web/dist/` を再ビルドし、既存 Web 単体試験（Vitest）が通ること。
- [ ] AC3: 他エンジン（Copilot / Muse）および別機器（実 OpenSSH A↔B）での E2E スモーク — `scripts/smoke_other_forks.py` により、
  1. ローカル環境で Copilot および Muse のフェイク CLI 実行体（実 PTY 内の実行プロセス＋正規セッション報告）に対し、`agent_fork_preview`・`agent_fork_worktree_preview`・`agent_fork_start`（同一ディレクトリ）および `agent_fork_worktree_start`（worktree＋`first_notice: true`）が子ペイン起動・`agent_fork_status == ready`・`agent_fork_notice_status == sent` まで完了すること。
  2. 実 OpenSSH A↔B 環境で、A のブラウザ（実 Chromium 採用版 Vue）から別機器 B を選択し、B 上の稼働エージェント（Claude/Codex/Copilot 等）に対して `AgentForkDialog` を開き、プレビュー取得→分岐実行→B 側に新しい子ペインが作成されて `ready` に到達し、`pageErrors == []` であること。あわせて B 側への未認証アクセス（401）および `AgentUsageAccounts` のリモート拒否（`authentication_required`）を確認すること。
- [ ] AC4: 台帳・回帰・独立レビュー — `T8.18.other-forks` を `accepted` に同期して `T8.18` を `完全受入`（11/11）とし、`migration-progress.py --check --previous`、`aidev smoke`（17/17）、独立最終レビュー（`FINDINGS: 0`）、`aidev verify --strict` を通す。
