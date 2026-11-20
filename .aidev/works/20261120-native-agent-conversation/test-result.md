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

## T2の負対照

実記録を候補取得とopenの間で移動し、別の実記録へ改行位置も変えて置換した。修正前に両方の期待値が失敗した。

```text
$ cargo test --offline --locked -p sodashitsu-agent-usage --lib source::conversation
test source::conversation::tests::retries_when_the_chosen_record_disappears_after_metadata_lookup ... FAILED
test source::conversation::tests::cursor_resumes_after_append_but_rejects_replacement_and_non_newline_boundaries ... FAILED
assertion `left == right` failed
  left: None
 right: Some("読み直した記録")
assertion `left == right` failed
  left: InvalidLimit
 right: ConditionChanged
test result: FAILED. 3 passed; 2 failed; 0 ignored; 0 measured; 16 filtered out; finished in 0.00s
```

## T2の結果

- `cargo test --offline --locked -p sodashitsu-agent-usage` は21件成功した。既存の利用状況、Claudeの新しい記録、Codexの同名異ID、リンク拒否も確認した。
- 候補の名前を実際に移動させると、同じ期限で再探索して次の記録を読んだ。追記は以前のカーソルで一回だけ読めた。改行位置も変わる置換は変更として扱い、現在のファイルの行途中は入力として拒否した。
- 実疎ファイルの2GiBちょうどの位置は再利用でき、1バイト超過の記録は選ばれなかった。
