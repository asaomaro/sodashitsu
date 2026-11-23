# 調査 · グラフに並べるローカルペイン

## A1 · 固定のグラフの種別と構成

固定TypeScript `176b20258b2082fa92b70abebc07e08e3023caef` の `packages/protocol/src/graph.ts` はローカルノード512件、遠隔64件を定義する。 `packages/client-core/src/graph/nodeKey.ts` は機器と完全なペインIDでノードを識別し、可変の表示名をキーに使わない。 `packages/server/src/graph/graphStructure.ts` と `packages/client-core/src/graph/reconcile.ts` は、その機器の構成とローカルペインの所属からグラフに置くノードを得る。 `docs/agent-graph.md` の「ノード」「サブエージェント」はすべてのローカルペイン、現在の担当、取得済みの子の件数を表示する。新規Rust版の識別は現在のUUIDとlocalを用いる。

## A2 · Rustの現行構成と報告

`crates/domain/src/model.rs::{Workspace,Tab,Pane,PaneContent}` が保存順と表示名、端末とアプリを区別する。 `crates/server/src/runtime/panes/hub.rs` は現在の実行、停止・終了の状態、報告を同じ `Slot` に持つ。 `hub.rs` の `ReportKind::Parent` と `ReportKind::Subagents` は進行中の同じrunを照合し、既存の報告をコピーする。現行の `crates/server/src/runtime/ws.rs` は認証済み接続ごとの期限、JSONのバイト数、管理リクエスト上限を持つ。既存のHub操作を使い、一回のスナップショットから取得する。各ペインへの別のHTTPや子プロセスを作る必要はない。

`crates/domain/src/validate.rs::snapshot` はセッション全体のペインを `sodashitsu_domain::MAX_PANES`（64件）に制限する。現行構成を読む今回の上限はこの既存値を使う。TypeScript側のローカル512件は元のグラフ専用の上限。 `crates/protocol/src/{agent_report,subagent_report}.rs` では報告の有無と既知件数、計測が不完全になった印が独立している。

## A3 · 実行検証

`scripts/smoke_agent_observation_runtime.py` は隔離したサーバーと実PTY、固定のエージェント報告を用いる。現行の管理WSと既存のペイン起動・停止で構成と実行を変え、APIの結果と比較できる。
