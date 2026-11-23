# 調査 · Linux端末版で単純な質問に答える

- 固定TypeScript `176b20258b2082fa92b70abebc07e08e3023caef` の `packages/tui/src/modes/AskController.ts` が現在の質問を管理し、元のIDで回答・取消を確定する。`AskFormDialog.ts` が選択と決定を分け、Escで取り消す。
- Rustの `crates/server/src/runtime/ws/questions.rs` は現在の `question_subscribe_single`、`question_list`、本文、`question_respond` を管理接続に束縛する。`crates/protocol/src/pane_question.rs::Form` が表示してよい形式を判断する。
- `crates/tui/src/connection/tab.rs` は通常のタブの管理WSと入出力の要求IDを所有する。待機件数も同接続で別の応答として受けている。質問は本文と決定の一往復を専用の状態に置けば同じ接続を使える。
- `crates/tui/src/view/tab.rs::pick_workspace` と `crates/tui/src/interactive.rs` は、描画中に古い入力を破棄し、元の画面の受信を止めずに一時画面を作る。フォームも既存の描画と端末送信の境界を共有する。
