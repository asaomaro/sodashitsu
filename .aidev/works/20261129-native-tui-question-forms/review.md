# レビュー記録

## タスク点検ログ

- [should][conv:-] `crates/protocol/src/pane_question.rs::Submission::check_size`。T1 R1。既存answersとother/comments/noteの合計48 KiBの直前・ちょうど・超過、および補足なしの現行上限の検証が不足。対応: T1で実エンコード境界を追加し、正例と意図した1バイト超過の負対照で検証済み。
- [should][conv:-] `crates/server/src/runtime/ws/questions.rs::subscribe`、`panes/tests/pane_questions.rs`。T1 R1。Textの遠隔登録拒否・失効資格・Single通知の包含関係の検証が不足。対応: T1で実ブリッジWSの拒否、失効後の操作、新規登録、通知包含を検証済み。

T1独立再点検R2は `CHECK: ok / FINDINGS: 0`。rootの候補固定後のRust検証43件も成功。work全体のcrossと最終レビューは後続タスク後に実施する。

- [should][conv:-] `web/src/pane-questions.ts::visibleQuestions`。T2 R1。必須textの空文字を条件値に含め、空文字のshow_ifが成立していた。現行Rustの条件に合わせて空textを常に除外し、回帰unitを追加。対応: 修正済み、負対照は意図した可視ID差で失敗し復元後成功。T2 R2は指摘0件。

- [must][conv:-] T3 R1。`view/tab.rs::write_overlay` と `show_question_form` が編集後の描画でもsuspendとpending-input破棄を行い、描画中の次の文字が欠落する。対応: 初回の隔離と再描画時の編集・確定鮮度を分離して修正済み。分割キーを含むunitと実ビルド負対照で確認。
- [should][conv:-] T3 R1。`view/tab/questions/form.rs::frame` のフォーカス範囲計算が長文欄で先頭を選ぶため、末尾のカーソルに追従できない。対応: 操作中の候補・行・文字カーソルへ追従するよう修正済み。5行画面のunitと実ビルド負対照で確認。

T3独立再点検R2は `CHECK: ok / FINDINGS: 0`。rootの固定候補TUI unit279件成功、2件の負対照が意図した実行時失敗となり、復元後は保存済み同一正例で成功。T4の実PTY結合とcross・fresh finalは未完了。

## 全タスク横断点検

独立cross R1: `CHECK: ok / FINDINGS: 0`。共有Submission、表示条件、既定値とVue/TUI変換、能力分類、接続・送信所有を照合。D7の空multi・D9の空text修正を含む。外部一次資料の照合と実行はrootが担当する。fresh finalは正式test後に別コンテキストで行う。

## 最終独立レビュー R1

実装・crossとは別の新しいTerra mediumコンテキストで全差分と要件・仕様・13AC・実行記録を点検。`CHECK: ok / FINDINGS: 0`。残るmust/should/nitはいずれも0。レビュー補助文書は不要と判断し、test-resultのAC表とevidenceを導線とする。rootの一次TS照合と実行結果にも追加の未解決事項はない。

## deliver時の進捗補助変更のfocused独立再点検

同じ独立レビュー担当が新しい4行の集計補助差分・親台帳・progressNote・対象外を点検し `CHECK: ok / FINDINGS: 0`。固定note・重みは不変で、得点加算はT9.03の1段階のみ。製品コードの変更はない。
