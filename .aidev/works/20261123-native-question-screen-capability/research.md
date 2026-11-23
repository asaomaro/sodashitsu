# 調査 · 対応する質問だけを端末向けの画面に届ける

- 固定TypeScript `176b20258b2082fa92b70abebc07e08e3023caef` の `packages/tui/src/modes/AskController.ts` は受け付けた質問を端末のダイアログへ送り、元の質問IDで回答か取消を確定する。Rustの最初の端末画面では単純な選択を扱うため、届く質問を表現可能なものに絞る必要がある。
- `crates/protocol/src/pane_question.rs::Form` が現行の質問構造と回答を検証する。`pane_question/sources.rs::Definition` は添付の参照をフォームから分ける。添付を用意する前に対応画面の有無を調べられる。
- `crates/server/src/runtime/questions.rs::Broker` は現在の稼働実行、登録済み画面、質問と応答の所有を扱う。今は画面の対応形式を問わず、どれかが登録されていれば受付する。
- `crates/server/src/runtime/ws/questions.rs` は通常ログイン、SSHの現行接続先、一覧・本文・媒体と回答を同じ登録で扱う。 `web/src/client.ts` のブラウザーは `question_subscribe` を現行の引数で使う。
