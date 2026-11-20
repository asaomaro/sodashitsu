# 検証結果

## T1 · 長時間待機した入力欄

追加した実VTの試験を、画面判定の修正を入れる前に実行した。

```text
failures:

---- detect::tests::claude_composer_without_agent_navigation_requires_its_exact_footer_and_empty_input stdout ----

thread 'detect::tests::claude_composer_without_agent_navigation_requires_its_exact_footer_and_empty_input' (3370746) panicked at crates/agent-observation/src/detect/tests.rs:327:5:
assertion `left == right` failed
  left: None
 right: ScreenIdle
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    detect::tests::claude_composer_without_agent_navigation_requires_its_exact_footer_and_empty_input

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 37 filtered out; finished in 0.00s

error: test failed, to rerun pass `-p sodashitsu-agent-observation --lib`
```
