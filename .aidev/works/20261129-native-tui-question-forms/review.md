# レビュー記録

## タスク点検ログ

- [should][conv:-] `crates/protocol/src/pane_question.rs::Submission::check_size`。T1 R1。既存answersとother/comments/noteの合計48 KiBの直前・ちょうど・超過、および補足なしの現行上限の検証が不足。対応: T1で実エンコード境界を追加し、正例と意図した1バイト超過の負対照で検証済み。
- [should][conv:-] `crates/server/src/runtime/ws/questions.rs::subscribe`、`panes/tests/pane_questions.rs`。T1 R1。Textの遠隔登録拒否・失効資格・Single通知の包含関係の検証が不足。対応: T1で実ブリッジWSの拒否、失効後の操作、新規登録、通知包含を検証済み。

T1独立再点検R2は `CHECK: ok / FINDINGS: 0`。rootの候補固定後のRust検証43件も成功。work全体のcrossと最終レビューは後続タスク後に実施する。

- [should][conv:-] `web/src/pane-questions.ts::visibleQuestions`。T2 R1。必須textの空文字を条件値に含め、空文字のshow_ifが成立していた。現行Rustの条件に合わせて空textを常に除外し、回帰unitを追加。対応: 修正済み、負対照は意図した可視ID差で失敗し復元後成功。T2 R2は指摘0件。
