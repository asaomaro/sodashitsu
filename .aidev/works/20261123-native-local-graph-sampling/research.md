# 調査 · 自動取得の引継ぎ

## A1 · 固定TypeScript

固定版 `176b20258b2082fa92b70abebc07e08e3023caef` の `packages/server/src/agent/AgentMonitor.ts` を確認した。`tick` は全paneで期限を見ており、`maybeJudge` は同一paneで二重に実行しない。出力あり500ms、無出力1秒、再確認100msの3種類がある。`judge` は前面ジョブと現行ホストの画面を採り、一貫した観測を既存のTrackerに入れる。`graph/LocalAgentPort.ts` と `graph/GraphEngine.ts` は通常の状態イベントを読み、端点と発火状態の照合を行う。既存Rustでも同じ所有者と同じ物理採取の経路を選ぶ。取得対象は現行の線に絞り、全paneを100msごとに調べる処理は使わない。

## A2 · 現行Rustの受付と物理所有

`crates/server/src/runtime/agents/binding.rs` のSourceに結び付いた `Context::admit` と、`resources.rs` の実IOプールを参照した。通常は同時2件・受付毎秒8件、物理仕事は1秒。受付に所有枠を付け、物理workerと所有者のTicketの双方が完了するまで残る。入力用のプロセス像は入力の根拠を持つ既存の呼出しでのみ取る。`panes/owner/observation.rs` はrun内250ms間隔で実PTYのVTと前面を取り、採用直前にVT・前面・権限・締切を照合する。新しい内部採取は同じ経路を使える。

## A3 · 構成、稼働、受け入れ

`panes/hub.rs` が通常Graph文書を読み、その確定後に有効な端点を `Handle::watch_graph` に反映する。開始、端末閉鎖、結果不明、再取得で範囲を更新する。ownerの割当世代と `BindingRun` が各runを区別できる。`agent-observation/src/tracker/timeline.rs` は実時刻3秒の初回猶予と5秒の鮮度、有効化の世代を扱う。既存の `owner_tests.rs` は採取を保留するGate、採用を留めるAdoptionGateと実PTYの前面を使い、`ws/graph/tests.rs` は通常の管理WSと実状態保存を使う。
