# 調査 · 連携の発火を裏付ける状態観測

## A1 · 固定元の状態と猶予

TypeScriptの固定点は `176b20258b2082fa92b70abebc07e08e3023caef`。`packages/server/src/agent/AgentTracker.ts` の起動3秒、同じ担当がworkingからidleに変わった場合の完了番号、可視の根拠が弱いidleだけを保留する分岐を参照した。 `packages/server/src/graph/LocalAgentPort.ts` は状態変化を購読し、元の端末読み取りと既存の入力を使う。

## A2 · 現行のRustの観測

`crates/agent-observation/src/tracker.rs` の `Tracker` が、実行・観測器・前面・プロセスの同一性に採番した現在の担当UUIDと、5秒の期限を持つ。通常の `Agent` と入力用の `ProcessImage` の期限を管理している。`crates/pty/src/linux/observation.rs` の `ProcessObservation::same_process` はプロセス同一性とstatを比較する。`crates/server/src/runtime/panes/owner/observation.rs` の `begin` と結果の採用は、実画面と所有されたrun・前面・画面改訂を前後で照合する。現在の呼出しは明示的で、一定時間のポーリングを呼ばない。

`crates/agent-observation/src/detect.rs` と `manifests.rs` は対応エンジンで確実な画面根拠だけを `ScreenIdle`・`ScreenWorking`・`ScreenBlocked` にする。`Evidence::None` には認証画面、履歴、曖昧な根拠が含まれる。固定元の「根拠が弱いidle」をここで新たに肯定せず、未知として連続性を切る。

## A3 · 発火側の契約と試験

`crates/domain/src/graph_links/trigger.rs` は同じrunと担当UUIDの組を受け、完了番号と承認回番号を比較する。旧回の再利用、別実行と初回からの発火を除く。今回の観測は同じ組と番号を供給するが、グラフの有効化・監視の配線はまだ行わない。`crates/agent-observation/src/tracker/tests.rs` の隔離PTY・実前面の同定とVT画面の試験を利用できる。
