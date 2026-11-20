# 検証結果

## T1 · 予約コア

`cargo test --offline --locked -p sodashitsu-schedules` の24件が全て成功した。16KiBの多バイト本文と上限+1、改行とタブ、入れ子のペーストマーカーと空、制御文字を確認した。配送不明はエージェントの履歴だけに保存でき、再起動で同じIDと結果を保持する。

初期実装はマーカーだけの管理入力を受理し、最初のテストが失敗した。マーカーを保存文書でも除去していた時点の負対照は、不正な予約本文を拒否する判定で失敗した。

```text
test definition::tests::agent_schedule_validates_the_text_left_after_nested_paste_markers ... FAILED
test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 21 filtered out
/jobs/0/draft/action/text
test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 23 filtered out
```
