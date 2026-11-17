# 統合テスト結果: native apps family

## 親D4: 受付後HTTP失敗の効果分類
actual runtime control.rs:84/semantic.rs:135はqueue受付後にCallerGrantを再検査するJournal.getを呼ぶため、HTTP4xxだけから未実行とは言えない。05 ownerは試行後unknownだが、04 CLIは明示4xxをnoneとする。このproducer→consumer不整合を既存CLI HTTP契約の期待値を現在の保証へ更新して再現した。literal HTTP peerはconsumer検証であり、actual native権限を偽造した成功fixtureではない。

## 失敗の証跡
```
$ cargo test --locked -p sodactl --test plugin_operations post_attempt_http_failure
   Compiling sodactl v0.1.0 (/workspaces/sodashiitsu-rust/crates/sodactl)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 1.44s
     Running tests/plugin_operations.rs (target/debug/build/sodactl/dbfbdfe6868048d7/out/plugin_operations-dbfbdfe6868048d7)

running 1 test
test post_attempt_http_failure_keeps_id_unknown_effect_and_never_echoes_author_or_headers ... FAILED

failures:

---- post_attempt_http_failure_keeps_id_unknown_effect_and_never_echoes_author_or_headers stdout ----

thread 'post_attempt_http_failure_keeps_id_unknown_effect_and_never_echoes_author_or_headers' (478369) panicked at crates/sodactl/tests/plugin_operations.rs:134:5:
assertion `left == right` failed
  left: String("none")
 right: "unknown"
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    post_attempt_http_failure_keeps_id_unknown_effect_and_never_echoes_author_or_headers

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 11 filtered out; finished in 0.11s

error: test failed, to rerun pass `-p sodactl --test plugin_operations`
```

この失敗を理由として04 codingへ正式差し戻し、修正・negative・再test/reviewを経て親統合を再開する。家族全23smoke/全12ACは未受入。
