# 検証結果

## T1 · 実保存と公開

`cargo test --offline --locked -p sodashitsu-server --lib runtime::schedules` の3件が成功した。保存後に公開するrevision、起動時に同じ実行IDを中断として保存すること、不正文書の内容の保持を実ファイルで検証した。状態ルートを差し替えて保存が拒否された場合、以前の文書と公開済みrevisionが維持された。

公開処理だけを保存より前へ移動した負対照。

```text
test runtime::schedules::store::tests::schedule_failed_replacement_keeps_the_last_published_revision ... FAILED
assertion failed: !observed.has_changed().unwrap()
test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 878 filtered out
```
