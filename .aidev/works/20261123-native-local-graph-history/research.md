# 後続調査 · 配送履歴

## A1 固定のTypeScript
固定 `176b20258b2082fa92b70abebc07e08e3023caef` の `packages/server/src/graph/GraphEngine.ts::apply/send/record/getHistory`、`packages/server/src/surface/methods/graph.ts::graph.history`、`packages/protocol/src/graph.ts` を確認した。線単位で最新50件、メモリだけ、時刻と受理順で最新を決める。履歴を線指定または全体で読み、応答件数を制限する。状態は送信・待機・見送り・失敗、理由は列挙、成功の本文は200文字プレビュー。 `graph.fired` は原因のイベントの後に通知。設定の回数の永続化と履歴が別。

## A2 現行Rust
`crates/server/src/runtime/panes/graph_delivery.rs` はDomainが返した準備・待機・見送りの判定を受け取る。`runtime/panes/graph_jobs.rs` は実PTY結果の Written/Unwritten/Partial/Unknown と確定ファイルの失敗・結果不明を区別する。いずれもHubの単一管理ループで扱うため、同じ所有者で履歴の挿入順を決められる。保存した設定・回数のJSONに履歴は追加しない。結果不明で取得対象を一時解除しても、過去の記録は独立に保持できる。

## A3 現行の利用者入口
`runtime/ws.rs` と `runtime/ws/graph.rs` に通常管理WSのグラフ取得・確定がある。遠隔のターミナル接続にはローカルの線を渡さない。Vueの `web/src/components/GraphLinksPanel.vue` は現在の接続世代の管理と線単位の選択、再読込み済みの同期を持つ。既存の認証・Parser・応答サイズの偏りを確認したうえで、同じ画面から履歴を読める。実WSで配送→参照、削除後、古い接続の拒否と直近50件を確認する。

## A4 結果の確定と応答の上限

固定実装は `GraphEngine.ts::record` で受理順を加え、線ごとに古い記録を捨て、`getHistory` で時刻と受付順を降順に比較する。 `packages/web/src/components/graph/HistoryPanel.vue` は時刻・結果・理由・文面を表示する。固定版の継続通知と線の強調は今後のキャンバス作業へ渡す。現行Vueで線の初期取得と手動更新を同じ管理接続から行う。

現行 `crates/pty/src/model.rs::InputWrite` は書込み済みのバイト数、部分、未書込み、結果不明を区別する。Graphの遅延付き送信は本文と Enter を1つの送信結果に結び付けている。既存の手動割込み試験 `graph_completion_stops_before_enter_when_manual_input_wins` で部分の実バイトを確認できる。収められる応答の実サイズは `runtime/ws.rs::STATE_BYTES` と `ws/graph.rs::deliver` を使用する。実プロンプトの200 UnicodeスカラーはUTF-8で最大800バイト、JSON制御文字を含む場合は最大1200バイトなので、6400件の件数制限とは別に、最終JSONのバイト数で切り詰める。

現行入口の名前は `graph_read`、`graph_links_get`、`graph_links_update`。新しい履歴入口も同じ snake_case と grant を使う。通常管理 WS へだけ追加し、固定版の旧ワイヤー形式への別名は作らない。履歴のメモリは既存の文書上限512線と線ごと50件で抑える。
