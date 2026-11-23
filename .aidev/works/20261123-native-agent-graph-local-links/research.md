# 調査 · ローカル連携グラフの設定

## A1 · 固定TypeScriptの設定ロジック

固定 `176b20258b2082fa92b70abebc07e08e3023caef` の `packages/protocol/src/graph.ts` はトリガ・監督・承認代理、線の上限512、文面8 KiB、行1〜500、回数1〜100を定義する。 `packages/client-core/src/graph/validate.ts::{linkOwnIssues,linkRelationIssues,validateGraph}` は同じペイン、同じ向きと種類、同じ配下に同種監督を複数、本文が空で出力も無いトリガを拒否する。 `ops.ts::applyGraphOps` が候補の複製、連続適用、全体検証を行い、 `packages/server/src/persist/GraphStore.ts` が改訂と一つの永続化を直列化する。 `defaults.ts` と `docs/agent-graph.md` に向きと個別・全体停止の意味がある。

固定版のノードには表示位置と遠隔機器があり、互換・バックアップ経路もある。今回の現行の定義はローカル端末UUIDを直接両端にする。線の設定・収まる範囲・変更の原子性を移植し、座標や古い保存形式を持ち込まない。

## A2 · 現行Rustの構成と管理権限

`crates/domain/src/lib.rs::{new_id,SessionDocument,budget_depth,BoundedWriter}` が現在のUUID、厳密な保存形とデータ上限を所有する。 `crates/server/src/runtime/panes/hub.rs::State` は構成と端末のスロットを保持し、`Operation::GraphRead` が現在の構成を一回取得する。 `runtime/panes/mod.rs::Hub::call` は通常権限と有界キュー、Hubは一つの管理jobを直列に実行する。 `runtime/ws/graph.rs` は未認証を通さず、SSH内部actorを拒否し、物理接続を検証した公開を行う。先行の `graph_read` は現在のRust版のVueが利用する。

`crates/server/src/runtime/storage.rs::{StateFiles::work,replace,load_schedules,save_schedules,settle_domain}` は同じ私有状態ディレクトリ、排他、サイズ上限、原子的準備と確定を提供する。既存の通知や予定と同様、入手した状態とIOの確定は管理jobが扱い、利用者とのWSは結果の返答を所有する。

## A3 · 実測への入口

`scripts/smoke_agent_observation_runtime.py`、`smoke_operator_requests.py`、`smoke_machine_ssh.py` には独立サーバー、通常WS、真のPTYとSSHへの入口がある。`runtime/ws/graph/tests.rs` と `runtime/storage.rs` の試験は認証・返答の保留と原子的保存の失敗を制御する。線の接続・撤回・閉鎖・競合・復元は実サーバーで、時刻が重要な負の対照と保存の不明状態は制御可能な結合試験で観測できる。
