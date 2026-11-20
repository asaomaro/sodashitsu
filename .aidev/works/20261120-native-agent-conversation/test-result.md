# 検証 · 現在のペインの会話記録

## T1の負対照

修正前の抽出・カーソル契約で、追加した三つの条件が失敗した。

```text
$ cargo test --offline --locked --no-fail-fast -p sodashitsu-agent-usage -p sodashitsu-protocol --features sodashitsu-protocol/json --lib conversation
test conversation::tests::filters_codex_meta_generated_and_tool_records_using_native_shapes ... FAILED
test conversation::tests::oversized_record_followed_only_by_an_unfinished_line_has_no_continuation_yet ... FAILED
assertion `left == right` failed
  left: 3
 right: 2
assertion failed: !page.more
test result: FAILED. 5 passed; 2 failed; 0 ignored; 0 measured; 9 filtered out; finished in 0.07s
test agent_conversation::tests::request_only_accepts_current_identifiers_and_bounded_cursors ... FAILED
cursor
test result: FAILED. 1 passed; 1 failed; 0 ignored; 0 measured; 54 filtered out; finished in 0.00s
```

## T1の結果

- `cargo test --offline --locked -p sodashitsu-agent-usage -p sodashitsu-protocol --features sodashitsu-protocol/json` は読み取り側16件とプロトコル70件が成功した。
- 固定版の105件を100件と5件に分け、各メッセージの元バイト位置、本文、ロールと時刻を確認した。Codexのテキストとメタ・システム・非テキストを区別した。
- 未完行の追記、16MiB境界の両側、Unicode文字境界、実WSに渡せるJSONサイズと次のページへの継続、明示nullと不正な位置の型を確認した。
