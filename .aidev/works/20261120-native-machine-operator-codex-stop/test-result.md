# 検証結果

## T1 · 公式フックの入力とturn

実パイプの32KiB上限に戻すと、上限を超える公式Stopを報告するテストは失敗する。元の実装から参照する連携条件を保ち、128KiBのStop、上限+1、従来の別イベント上限、通知本文の除外とturnの重複を検証した。

```text
failures:

---- agent_hook::linux::tests::long_codex_stop_reaches_the_adapter_from_a_real_pipe stdout ----

thread 'agent_hook::linux::tests::long_codex_stop_reaches_the_adapter_from_a_real_pipe' (3532300) panicked at crates/sodactl/src/agent_hook.rs:381:13:
large Codex Stop reached the reporting adapter
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    agent_hook::linux::tests::long_codex_stop_reaches_the_adapter_from_a_real_pipe

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 50 filtered out; finished in 0.00s

error: test failed, to rerun pass `-p sodactl --bin sodactl`
```
