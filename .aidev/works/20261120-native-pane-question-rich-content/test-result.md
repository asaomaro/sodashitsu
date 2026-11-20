# 検証 · 条件と添付データを持つペイン質問

## T1 条件判定の負対照

任意のテキストの空文字をRustが条件に採用する状態で、共有fixtureを追加して実行した。省略と同じ可視状態を要求する検査が失敗した。

```text
   Compiling sodashitsu-protocol v0.1.0 (/workspaces/sodashiitsu-rust/crates/protocol)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 1.84s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-protocol/c5ee0879644719d0/out/sodashitsu_protocol-c5ee0879644719d0)

running 1 test
test pane_question::tests::conditions_follow_the_definition_order_and_only_use_accepted_answers ... FAILED

failures:

---- pane_question::tests::conditions_follow_the_definition_order_and_only_use_accepted_answers stdout ----

thread 'pane_question::tests::conditions_follow_the_definition_order_and_only_use_accepted_answers' (304687) panicked at crates/protocol/src/pane_question/tests.rs:58:13:
assertion failed: form.answer_outcome(explicit.clone()).is_ok()
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    pane_question::tests::conditions_follow_the_definition_order_and_only_use_accepted_answers

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 50 filtered out; finished in 0.00s

error: test failed, to rerun pass `-p sodashitsu-protocol --lib`
```

## T1 結果

- `cargo test --offline --locked -p sodashitsu-protocol --features json pane_question` は12件成功した。
- Vueの質問単体試験は9件成功し、型検査と配布ビルドが完了した。
- ビルドした `soda` と `sodactl` で、実CLIとChromiumの質問8件が成功した。条件付きの試験は無効定義2種、下書きの復帰、欄が消える際のフォーカス、画面を閉じる場合の保留、必須欄不足と隠れた欄を含む直接回答の拒否、最後の有効回答を確認した。試験の中継が送信フレームを書き換える直前にVueの送信値を記録し、書き換え後はサーバーのエラーフレームを照合した。
