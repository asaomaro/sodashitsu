# 調査 · 確定したローカル完了線からの送信

## A1 · 固定TypeScriptの発火と記録

固定版 `176b20258b2082fa92b70abebc07e08e3023caef` の `packages/server/src/graph/GraphEngine.ts` の `onStatus`、`apply`、`assumeBusy`、`recheck`、`send` を確認した。観測結果を関連線の元と先に配り、各線で判断する。送信が始まった先は、送り終わるまでは必ず作業中とみなす。送信後は新しい稼働または交代の観測、あるいは5秒まで持続する。既存線は規則の改訂を受け、追加された線は現在値で基準を取る。出力を読む間に設定や先が変わるため、送る直前に存在・停止・上限を再確認する。
`packages/server/src/persist/GraphStore.ts::recordRun` は成功を線ID単位で数え、通常の構成改訂は進めず、上限で止める。全体停止と個別停止を分け、個別再開で回数を戻す。Rustは書込み前に枠を永続化し、物理的な結果が不明な場合の超過を防ぐ。正常な送信と明確な未書込みを別の結果として扱える。

## A2 · 末尾行、通常のPTYと入力

`graph/LocalAgentPort.ts::tail` は元の端末の出力を反映し、折返しをつないだ末尾論理行を使う。`surface/methods/agent.ts::agent.prompt` は予期している担当を実際に書く直前に再確認し、現行のペーストモードで本文と送信キーに分ける。
現行Rustの `crates/terminal/src/view.rs::BufferView` はスクロールバック・セル・行末の折返し印を提供する。`crates/domain/src/graph_links/message.rs::trigger_text` は先の経路上限内で保存本文と末尾論理行を組み立てる。`panes/owner.rs::PromptVerification` と `crates/pty/src/linux/mod.rs::try_write_split_tracked_when` は同じOwnerでペースト・遅延・送信キー、手動入力による取消と各書込みの短い資格照合を行う。実行枠は16KiBの本文とペーストの囲み、送信キーを収める。結果は `Written`、`Unwritten`、`Partial`、`Unknown`。既存の操作スコープからClaude/Codexの実前面と空の編集欄を確認する仕組みを使える。一般のグラフ観測は入力用のプロセス像を取らないため、当該候補だけの直前の照合が必要。

## A3 · 現行の観測と永続化

`panes/graph_sampling.rs` は確定した線の現行の端点だけを選び、`agents/binding.rs` がSourceと現在の実行所有者・観測世代を照合する。所有者の `Tracker` は5秒の鮮度・完了番号・承認回を保持する。自動取得は既存の通常観測と同じ採取で、Hubは物理IOを待たない。現在 `Tracker` にある採用済みの小さな結果を、世代の証明を伴ってHubへ戻す経路が必要。
`panes/hub.rs::local_graph_links/graph_io` は通常のグラフ設定の永続化を待つときも、有界な通常PTY操作を進める。永続化に失敗した場合は旧値を維持し、結果不明で現在の対象を外す。`domain/graph_links/trigger.rs` の `Trigger` は設定、元、先、単調時刻のイベントと保留上限を扱う。実配送の前に現在の設定と両端で再照合し、同じ先の配送枠と線の永続枠を扱うRuntimeが必要となる。
