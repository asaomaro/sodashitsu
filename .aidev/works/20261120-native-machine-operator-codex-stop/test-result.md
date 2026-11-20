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

## T3 · 通常のCPU割当と信頼済み設定での実Codex

隔離した配布ビルド、実OpenSSH、実PTY、runごとの専用HOMEとループバックモデルを使用した。Codex自身に設定のハッシュを列挙させ、テストで用意したフックだけを専用HOMEで信頼した。公式Stopは空のJSONを返した。両SDKとも追加指示一回と同じIDのsent、原文の同一性、再受付の重複なしを確認した。実Codexの手入力で生じた下書き中は次の依頼がqueuedのままだった。

```jsonl
{"engine": "codex", "sdk": "rust", "actual_initial_model_input": true}
{"engine": "codex", "sdk": "node", "actual_initial_model_input": true}
{"sdk": "rust", "codex": "codex-cli 0.166.0", "matching_official_turn": true, "trusted_stop_stdout": {}}
{"sdk": "node", "codex": "codex-cli 0.166.0", "matching_official_turn": true, "trusted_stop_stdout": {}}
{"sdk": "rust", "official_idle_wait_seconds": 2.114}
{"sdk": "node", "official_idle_wait_seconds": 2.347}
{"engine": "codex", "sdk": "rust", "actual_followup_model_input": true}
{"engine": "codex", "sdk": "node", "actual_followup_model_input": true}
{"sdk": "rust", "manual_draft_kept_prompt_queued": true}
```

同じ信頼済み設定を使った旧配布ビルドの負対照。両SDKの同じrunで公式Stopまで届き、指示はqueuedで止まった。

```text
{"engine": "codex", "sdk": "rust", "actual_initial_model_input": true}
{"engine": "codex", "sdk": "node", "actual_initial_model_input": true}
{"sdk": "rust", "codex": "codex-cli 0.166.0", "matching_official_turn": true, "trusted_stop_stdout": {}}
{"sdk": "node", "codex": "codex-cli 0.166.0", "matching_official_turn": true, "trusted_stop_stdout": {}}
{"sdk": "rust", "official_idle_wait_seconds": 2.165}
{"sdk": "node", "official_idle_wait_seconds": 2.386}
{"sdk": "rust", "followup_state": {"instruction_id": "1d6bcc60-3185-4418-ad06-7eb542f6c354", "request_id": "f45f6216-7d92-4786-9d1b-7d57665c133b", "state": "queued", "task_file": "actual-followup-rust.md"}, "hook_events": ["SessionStart", "UserPromptSubmit", "Stop"]}
{"sdk": "node", "followup_state": {"instruction_id": "d3e4950c-73b9-4e6d-b0ce-70267d33301b", "request_id": "19a374e1-3890-4215-936f-91ff003a7fd3", "state": "queued", "task_file": "actual-followup-node.md"}, "hook_events": ["SessionStart", "UserPromptSubmit", "Stop"]}
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/scripts/smoke_machine_operator_real_input.py", line 494, in <module>
    run(args[0], args[1], args[2:], screen_only=screen_only, deferred=deferred, codex_stop=codex_stop)
  File "/workspaces/sodashiitsu-rust/scripts/smoke_machine_operator_real_input.py", line 476, in run
    run_fixture(partial(check, engine, hits, screen_only=screen_only, deferred=deferred, codex_stop=codex_stop),
  File "/workspaces/sodashiitsu-rust/scripts/smoke_machine_operator_project_exec_a.py", line 443, in run_fixture
    exercise_cases(aurl, atoken, astate, peer, workspace, rows, cwd)
  File "/workspaces/sodashiitsu-rust/scripts/smoke_machine_operator_real_input.py", line 356, in check
    pane, model_input = hits.get(timeout=12 if wait else 79)
                        ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
  File "/usr/lib/python3.12/queue.py", line 179, in get
    raise Empty
_queue.Empty
```

## 最終ビルド

独立したworktreeの `6a9f20e` で `aidev smoke` 3本が成功した。

- `--machine-operator-codex-stop` はCodexが渡す元のFIFOを継承する製品フック全体のstdoutが `{}\n` だけであることを検査した。実Codex 0.166.0の両runで、初回と追加をモデルで受け取った。公式StopからRust SDKは2.144秒、Node SDKは2.376秒後に追加を依頼した。実画面へ手入力した下書きでは次の指示がqueuedのままだった。
- `--machine-operator-real-input` は両SDKによる両エンジンの初回指示と、両SDKによるClaude Codeの通常の追加指示をモデルで受け取った。
- `--machine-operator-deferred-claude` は公式通知から17秒以上経過した両会話で、同じ指示IDの追加をモデルで受け取った。
- 元のFIFOを使った旧製品の負対照でも両会話のStopログは記録され、同じIDがqueuedのままモデルには届かず、期限で失敗した。
