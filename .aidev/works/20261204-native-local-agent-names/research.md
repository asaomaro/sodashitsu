# 調査 · 現在instanceの名前

## 結論と解消する点
root一次照合P1–P8が根拠。名前は保存pane labelや物理trackerの状態ではなく、現在instanceに付く軽いruntime metadata。旧wire/旧名alias互換を追加せず、UUID/prefixの意味を保つ明示参照を使う。現在の通常観測はownerが直接Callerへ返すため、Name metadataの付与を通る経路とGraph/UIの同一性をdesignで明示する。

## 実装アンカー
- A1 書式/型: TS P1の1–32 ASCII規則。Native `agent-observation/src/model.rs::{Agent,Reply}` のCopy固定型、`protocol/src/lib.rs` json cfg、`protocol/src/agent_start.rs::{Request,Reply}` と `agent_keys.rs::Target/Outcome`。名前の有界valueを使い、既存物理UUID/状態/完了を変えない。
- A2 所有/一意性: `panes/hub.rs::{Slot,State::active_run}`、`owner/observation.rs::{Observation,Activity,PinnedActor}`、`agent_jobs.rs::State::agent_job`、`agents.rs::{ObservationReply,Job}` と `panes/mod.rs::Hub::observe_agent`、`work_binding.rs::BindingScope`。名前・起動予約の有効性と同instanceへの付与を別の責務へ明確に置く。副作用は短いowner/Hub境界で確定し、OS採取中にmetadata lockを保持しない。
- A3 初期名/CLI: `panes/agent_start.rs::{Reservation,Proof,Receipts,Hub::agent_start}`、`ws/agent_keys.rs::finish_start/start`、`sodactl/src/{agent_start,agent_monitor,agent_prompt,agent_keys,agent_read,graph_reads}.rs`。既知の二段入力を維持し、名前競合を入力前に拒否、first observed UUIDとreadyの対応を固定。名前を途中で再解決して別actorへ送らない。
- A4 表示/試験: `web/src/agent-observation.ts::{AgentSummary,agentSnapshot}`、`components/AgentObservation.vue`、`web/src/agent-graph.ts::GraphPane`、`crates/tui/src/view/tab/graph.rs` とmanagement-clientのgraph projection。既存の実UID私有PTY/CLI fixtures (`test_graph_pty.rs`、`scripts/smoke_cli_agent_start.py`等) を再利用し、正式一回で結合を確かめる。新しい見た目/一般フォーム基盤を作らない。

## 実装時の注意
- `PinnedActor.current()`だけではexec像の変化を確定できない。名前解決/適用は現在のUUID観測と寿命を再確認する。名前は入力の権限ではない。
- 名前をRaw JSONへ足す場合、RustとVue/TUIの厳密parser/出力上限を同じ現行型に揃える。通常の任意metadataの不存在と旧wireの互換推測を混同しない。
- TSは同instanceの周期更新だけ名を保持し、null/交代へ引継がない。予約の名前は最初の新検出で消費、種類一致時だけ付く。nativeでは原典の狙いを保ち、予約/成果のIDはUUID。
- 初期名の確定前の解放と確定後の生存名を区別し、初期名を確定したUUIDと準備確認UUIDを一致させる。外側期限/切断でも既知の入力結果を消さない。
