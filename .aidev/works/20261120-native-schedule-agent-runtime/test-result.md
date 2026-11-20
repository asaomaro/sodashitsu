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

## T3 · 公式会話、実PTY、保存済みの送信権限

実際の公式報告ソケットと前面プロセスを使った実PTY試験が成功した。保護画面、貼り付けモード無しの改行とタブ、別runの観測、通常RESTの報告読み取り、既存の観測2枠が使用中の場合を各経路で拒否した。会話変更で旧予約の待機を終了し、次の予約は新会話を選んだ。本文を受領した後のContinuedはEnterを止め、同じ予約の権限では後の待機世代にも書けなかった。

会話世代の終了通知だけを外すと会話更新後の1秒待機がElapsedとなった。一度だけ使う判定を外すと後の世代への同じ権限の二度目の入力受付に成功し、拒否の検査が失敗した。どちらの負対照も復元した。関連する既存のwork bindingの3件、実Codexの空欄と本文後の失効、および遠隔の追加入力が成功した。
