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

## T2 · 追跡付きの二部入力

`cargo test --offline --locked -p sodashitsu-pty --features process` はライブラリ40件と実Linux相互作用6件が成功した。実PTYで16,384バイトの多バイト本文とマーカー、別に読んだEnterを照合し、子自身の時計で間隔を検査した。通常入力の8,192バイト上限と、片方だけのキュー投入、追跡付き上限+1を確認した。既存の直接実PTY試験での撤回・部分結果も成功した。`cargo check -p sodashitsu-server --tests` を通した。

キューの入口に通常入力の上限を使わせた負対照では、16KiB本文が `TooLarge` になった。実際の二部入力の間隔だけをゼロにする負対照では、次の失敗が得られた。

```text
physical delay: 1.203115ms
test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 39 filtered out
```
