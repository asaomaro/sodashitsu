# 仕様設計: 他の対象エンジンと別機器での分岐（T8.18.other-forks）

## 1. 方針と既存資産
- ローカルにおける他エンジン（`codex`, `muse`, `copilot`）の分岐実装は `crates/server/src/runtime/ws/agent_fork.rs`・`copilot_fork.rs`・`muse_msp.rs`・`panes/fork_child.rs`・`web/candidate/native-fork.ts`・`AgentForkDialog.vue` に既実装である。
- 未接続箇所は、別機器（SSH ブリッジ上の `Role::TerminalClient`）での fork 認可・所有権伝播、フロントエンドの `localManagementConnection()` / `LOCAL_MACHINE_ID` 固定ガード、および他エンジン（Copilot/Muse）＋別機器 E2E 検証である。

## 2. Server 側設計（`crates/server`）
### 2.1 `ws/history.rs` のロール・接続認可と応答フェンス
- `start()` 冒頭の `shared.actor.as_ref().is_some_and(|actor| actor.role() != Role::TerminalClient)` は維持する。
- `Method::AgentUsageAccounts | Method::AgentUsageInsights | Method::AgentUsageAccountCost` は現行通り `shared.actor.is_some() || !connection.is_normal_for(&shared.clients)` でローカル専用とする。
- 6 つの `Method::AgentFork*` は、以下の条件を満たす場合のみ許可する（`operator_requests/resume.rs:79-94` と同一規約）:
  - `shared.actor` が `Some(actor)` の場合: `connection.belongs_to(&shared.clients)` かつ `actor.role() == Role::TerminalClient` かつ `actor.secret().is_some_and(|secret| connection.check_session(&secret).is_ok())`。
  - `shared.actor` が `None` の場合: `connection.is_normal_for(&shared.clients)`。
- `deliver()` において、`PublicationScope::Report`（`ForkPreview` / `ForkWorktreePreview`）の `scope.publish_report(&prepared.connection, prepared.attachment.as_ref(), ...)` および `PublicationScope::Run`（`ForkStatus`）の `prepared.connection.publish_with_attachment(prepared.attachment.as_ref(), ...)` に `prepared.attachment.as_ref()` を渡し、失効済み `actor` への応答配信を確実に遮断する。

### 2.2 `ws/agent_fork.rs` / `readiness.rs` / `panes/{fork_child.rs,work_binding.rs,owner.rs}` / `agents/binding.rs` の所有権伝播
- `ws/agent_fork.rs`:
  - `inspect()` で `shared.panes.binding_scope(target.clone())` を `shared.panes.conversation_scope(target.clone(), shared.actor.as_ref())` に置換する。
  - `bind_fork_source()` で `shared.actor.as_ref().map(Actor::downgrade)` を `ForkSource::new(...)` へ渡す。
  - `launch_child()` で、ローカル通常セッション（`shared.actor.is_none() && !secret.is_bridge()`）のみ `shared.agents.names.reserve_fork_start` / `arm_graph_start` を行う（グラフ名自動バインドはローカル専用境界とし、リモートブリッジ接続では空回り予約を作らない）。`shared.fork_readiness.record(...)` に `shared.actor.as_ref().map(Actor::downgrade)`（または `shared.actor.clone()`）を渡す。
- `panes/work_binding.rs`:
  - `BindingScope::publish_report_to_run()` に `attachment: Option<&WeakActor>` を追加し、内部で `connection.publish_with_attachment(attachment, ...)` を呼ぶ。
- `panes/fork_child.rs`:
  - `ForkSource` に `actor: Option<WeakActor>` を追加する。
  - `ForkSource::with_current()` で `self.scope.publish_report(&self.connection, self.actor.as_ref(), ...)` を呼ぶ。
  - `ForkWrite::with_current()`・`ForkMspWrite::with_current()` の `publish_report_to_run` 呼び出しへ `self.source.actor.as_ref()` を渡す。
  - `ForkChild::wait_for_shell_until()` で `source.connection.check()` に加えて `source.actor.as_ref().is_none_or(WeakActor::current)` を確認し、SSH 切断時は即座に中断する。
  - `State::create_fork_child()` で `source.actor` が `Some(actor)` の場合は `source.connection.belongs_to(&self.clients) && actor.current() && actor.owns_terminal_session(&source.connection.session())`、`None` の場合は `source.connection.is_normal_for(&self.clients)` を検証する。
- `ws/agent_fork/readiness.rs` および `panes/owner.rs`:
  - `readiness::monitor`・`notice_outcome`・`BindingRun::fork_notice_with_report`・`PromptAuthority::ForkNotice` に `actor: Option<WeakActor>` を伝播し、`grant.publish_with_attachment(actor.as_ref(), ...)` および `report.publish_report(grant, actor.as_ref(), ...)` によって失効済み `actor` からの最初の知らせ（first-notice）PTY 入力を遮断する。
- `agents/binding.rs`:
  - `ForkReader` に `actor: Option<WeakActor>` を追加し、`fork_reader` / `fork_input_reader` が `actor: Option<&Actor>` を受け取る。
  - 対称な fail-closed 認可を行う: `secret.is_bridge()` の場合は `actor` が `Some(actor)` かつ `actor.role() == Role::TerminalClient && actor.current() && actor.downgrade().owns_terminal_session(secret)` のみ許可し、`!secret.is_bridge()` かつ `actor.is_some()` の逆転不一致も `Failure::Unauthorized` で拒否する。
  - `TargetAuthority::ForkRead(reader)` の検査（`check()` / `with_current()`）で `reader.actor.as_ref().is_none_or(WeakActor::current)` を確認する。

## 3. Web 側設計（`web/`）
- `web/src/client.ts`:
  - `summaryConnection()` に `realm = this.realmGeneration` と `connection = this.connection` の捕捉・照合（`connection !== null && this.connection === connection && this.realmGeneration === realm`）を追加し、レルムや接続切替時に確実に stale 判定となるようにする。
  - `readForkPreview`, `currentForkChild`, `forkControl` で `this.localManagementConnection()` の代わりに `this.summaryConnection()` を使用する。
  - `currentForkChild` の `/api/v1/panes/{id}/status` 読取りでは `this.env.binding` 存在時に `{ readOnly: true, parse: machineJSON }` を使用する。
- `web/adopted/packages/web/src/components/PaneFrame.vue`:
  - `agentActions` のフィルタで `!pane?.agent` 時でも `'fork'` を許可する（`['messages','summary','notes','todos','fork']`）。
- `web/adopted/packages/web/src/components/agentFork.ts`:
  - `forkUnavailableReason(pane, local)` で `pane.agent === undefined`（リモート機器で `watchAgentDisplay` が非接続の通常状態）かつ `pane.agentSession` が対応エンジン（`claude`/`codex`/`muse`/`copilot`）と妥当な `sessionId` を持つ場合は `null`（選択可能）を返し、最終判定はサーバーの `agent_fork_preview` に委ねる。
- `web/adopted/packages/web/src/components/AgentForkDialog.vue`:
  - `capture(id)` から `machines.selectedId !== LOCAL_MACHINE_ID` 制限を外し、`const machine = machines.selectedId;` と `const connection = native.client.summaryConnection();` を捕捉し、`current()` で `machines.selectedId === machine` を検証する。
- `web/dist/` を `npm run build` で再生成する。

## 4. E2E スモーク設計（`scripts/smoke_other_forks.py`）
1. **ローカル Copilot & Muse 分岐**:
   - 一時 Git リポジトリ＋隔離 `PATH` に配置した実行可能なフェイク `copilot` / `muse` スクリプト（`copilot` は `copilot_fork` プロトコル、`muse` は `muse_msp` プロトコルに準拠し、起動後に正規のセッション報告を行う実プロセス）を実 PTY 上で起動。
   - Copilot・Muse それぞれについて `agent_fork_preview` → `agent_fork_start`（同一ディレクトリ）および `agent_fork_worktree_preview` → `agent_fork_worktree_start`（worktree + `first_notice: true`）を実行し、`agent_fork_status == ready` および `agent_fork_notice_status == sent` を確認。
2. **実 OpenSSH A↔B 別機器分岐（実 Chromium 採用版 Vue）**:
   - `smoke_machine_ssh.py` の OpenSSH サーバー経由で A→B を接続し、B 側でフェイク `codex`（または `copilot`/`claude`）を実 PTY で稼働させ正規セッション報告を行う。
   - B 側直接 WS の未認証 401 およびリモート管理 WS 上での `agent_usage_accounts` 拒否（`authentication_required`）を確認。
   - 実 Chromium で A の採用版 Vue を開き、マシン切替で B を選択 → B ペインから `AgentForkDialog` を開く → プレビュー表示（`Available`）確認 → 分岐確定ボタン押下 → ダイアログ内 `[data-fork-stage="ready"]` 到達・B 側への子ペイン追加・`pageErrors == []` を確認。
