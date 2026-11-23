# 調査 · ローカル連携の発火判定

## A1 · 固定したTypeScriptの状態機械

`/tmp/soda-node-reference.lWon63BX/source` の `176b20258b2082fa92b70abebc07e08e3023caef` を調査した。
`packages/server/src/graph/TriggerState.ts` の source/target/config/tick、`TriggerState.test.ts` の実例、`GraphEngine.ts` の状態の受取と送信前の確認を参照する。安定期間1秒、待機30分、時間を入力とする判定、同じ完了番号や起動時の値から発火しない、待機中の新しい発火は先に旧候補を失効させてから送り先を判定する、設定変更時に進行中のapprovalを基準とする、送り先が承認待ちなら見送る条件を利用する。Rust側の実行IDを含む送信根拠を返し、待機後の別の実行やエージェントへ配送先を変えない。

発火元の `AgentTracker.ts` は現在のエージェントの稼働から待機への確定で番号を増やす。固定元の `LocalAgentPort.ts` は変化イベントを受け、既存の読取りと入力に配線する。

## A2 · 固定した文面

`packages/client-core/src/graph/message.ts` とテストの `stripControl`、`outputText`、`limitOutput`、`buildTriggerText` を確認した。改行とタブを保持しつつANSI/C1と方向変更文字を除き、挿入は各箇所のバイト予算で末尾を選び、省略があれば表示する。固定元の1MiBと、後続の配送経路が指定した上限を両方適用する。現行の経路が異なる場合は組立てにその上限を明示して渡す。

## A3 · 現行のドメインと配送

`crates/domain/src/graph_links.rs` が線種・待機方針・8KiBの文面・500行上限を検証する。既存の `crates/server/src/runtime/panes/prompt_input.rs` と `schedules/agent.rs` が、実行・報告世代・前面の入力待ち・失効を照合してから入力する。
`crates/protocol/src/agent_report.rs` が所有されたClaude/Codexの報告を保持する。これだけで承認の検出や完了番号の常時配信が揃ったとは扱わない。Rustの確実な状態イベントと既存入力への結線は後続の受け入れが必要。
