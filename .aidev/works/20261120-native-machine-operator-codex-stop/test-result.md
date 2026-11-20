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

## T2 · 現在の入力欄と書き込みの撤回

権限画面を出した実PTYのペインソケットにStopを報告した。Bはqueuedで、本文はゼロバイトだった。同じrunで空欄表示に変えて本文を観測し、同じturnのContinuedを報告するとEnterが届かず、Bは同じ指示IDをunknownとした。ContinuedからPTYガードの失効だけを外した負対照はsentになった。操作のRust試験5件は成功した。

```text
failures:

---- runtime::machines::scope::tests::machine_launch::actual_codex_stop_needs_an_empty_composer_and_continued_revokes_enter stdout ----

thread 'runtime::machines::scope::tests::machine_launch::actual_codex_stop_needs_an_empty_composer_and_continued_revokes_enter' (3552285) panicked at crates/server/src/runtime/machines/scope/tests/machine_launch.rs:1902:13:
assertion `left == right` failed: {"instruction_id":"39e76d0b-2d9c-4c5e-ad14-34a8e04d118d","request_id":"e4e00f73-326d-47e9-a167-4d61096423cb","state":"sent","task_file":"codex-followup.md"}
  left: String("sent")
 right: "delivering"
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    runtime::machines::scope::tests::machine_launch::actual_codex_stop_needs_an_empty_composer_and_continued_revokes_enter

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 876 filtered out; finished in 7.13s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```
