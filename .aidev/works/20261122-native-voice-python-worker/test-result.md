# テスト結果 · RustによるPython音声ワーカーの所有

## 受け入れ基準ごとの検証

- AC1。固定TypeScript版のPython資産とライセンス29ファイルの全バイトを照合した。導入済みVOICEVOX CORE 0.17.1のCPU初期化、話者8の日本語WAVを一時のdataディレクトリで取得した。配布入口と同じRust CLIからファイルと標準出力を取得し、WAVの全フレームを読んで24 kHzの非ゼロPCMを確認した。合成モデルは導入先をそのまま参照した。
- AC2。同じRust所有のPythonワーカーで日本語2文を合成し、同じ親PID、別の実WAVと正常終了を確認した。誤ったUUID、終端前のEOF、上限を超える実子の応答では既存の出力を維持した。
- AC3。終了要求とリースを閉じる中止を使い分けた。Rustの実期限、CLIの初期化中と合成中のシグナル、Workerを保持したままの合成Futureの破棄、子の退出直前の保留、標準出力停止中のシグナルを検証した。親の回収、推論子の終了、同時に動かした無関係なプロセスの継続を照合した。ファイルの置換と取り消しの競合では、先に受理した操作が出力と終了結果を決める。

## 失敗の証跡

二つの負対照では、旧CLIが書込み停止後に終了できない状態と、子の退出より早く所有者が終了する状態が再現した。

```text
$ PYTHONDONTWRITEBYTECODE=1 python3 scripts/smoke_voice_python_worker.py /tmp/soda-native-voice-output-baseline/soda --blocked-output
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/scripts/smoke_voice_python_worker.py", line 148, in blocked_output
    assert child.wait(timeout=3) == 143
           ^^^^^^^^^^^^^^^^^^^^^
  File "/usr/lib/python3.12/subprocess.py", line 1264, in wait
    return self._wait(timeout=timeout)
           ^^^^^^^^^^^^^^^^^^^^^^^^^^^
  File "/usr/lib/python3.12/subprocess.py", line 2045, in _wait
    raise TimeoutExpired(self.args, timeout)
subprocess.TimeoutExpired: Command '['/tmp/soda-native-voice-output-baseline/soda', 'voice', 'synthesize', '--python', '/usr/bin/python3', '--assets-dir', '/tmp/soda-native-voice-dhccs8x5/assets', '--runtime-dir', '/tmp/soda-native-voice-dhccs8x5', '--data-dir', '/tmp/soda-native-voice-dhccs8x5/blocked-output', '--core-version', '0.17.1', '--speaker', '8', '--text', 'こんにちは。', '--output', '-']' timed out after 3 seconds

The above exception was the direct cause of the following exception:

Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/scripts/smoke_voice_python_worker.py", line 186, in <module>
    blocked_output(binary, root, assets)
  File "/workspaces/sodashiitsu-rust/scripts/smoke_voice_python_worker.py", line 150, in blocked_output
    raise AssertionError("voice CLI ignored SIGTERM while stdout was blocked") from error
AssertionError: voice CLI ignored SIGTERM while stdout was blocked
```

```text
$ SODA_TEST_VOICE_BINARY=/tmp/soda-native-voice-reaping-baseline/soda target/debug/build/sodashitsu-server/a123acf55b35865d/out/voice_worker-a123acf55b35865d --exact voice_cli_keeps_its_reaper_until_a_stopped_inference_process_can_exit
running 1 test
test voice_cli_keeps_its_reaper_until_a_stopped_inference_process_can_exit ... FAILED

failures:

---- voice_cli_keeps_its_reaper_until_a_stopped_inference_process_can_exit stdout ----

thread 'voice_cli_keeps_its_reaper_until_a_stopped_inference_process_can_exit' (3356482) panicked at crates/server/tests/voice_worker.rs:132:5:
CLI dropped the reaper before the inference child exited
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    voice_cli_keeps_its_reaper_until_a_stopped_inference_process_can_exit

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 1 filtered out; finished in 5.54s
```

## 起動確認

固定候補 `b48e94f7` を外部worktreeで検証した。実COREと所有境界の結合2件、期限とFutureの破棄の2件、ファイルの確定と取消の1件、共有ChildGroupを使う要約の回帰9件、配布CLIの実プロセス3シナリオが通過した。フォーマット・差分検査を含むaidevの起動確認3コマンドに成功した。ログは `/tmp/soda-native-voice-worker-fixed-b48e94f7.log`、退避した起動記録は `/tmp/soda-native-voice-worker-smoke-metrics-b48e94f7.yml`。

```text
smoke: 20261122-native-voice-python-worker
$ ./scripts/smoke --voice-python-worker

running 2 tests
..
test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 5.56s


running 2 tests
..
test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 1182 filtered out; finished in 1.58s


running 1 test
.
test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

ok voice CLI exits on SIGTERM with stdout physically blocked
ok voice CLI validates framed responses and only ends its owned processes
ok voice CLI generates full real CORE WAV files and stdout
$ /home/asaomaro/.cargo/bin/cargo test --locked --offline -p sodashitsu-server --lib runtime::agent_summary::executor:: -- --test-threads=2
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.20s
     Running unittests src/lib.rs (/workspaces/sodashiitsu-rust/target/debug/build/sodashitsu-server/58359acd0bff4bf2/out/sodashitsu_server-58359acd0bff4bf2)

running 9 tests
test runtime::agent_summary::executor::tests::summary_runner_executes_actual_cli_shapes_in_isolated_directories ... ok
test runtime::agent_summary::executor::tests::summary_runner_keeps_only_the_end_of_real_standard_error ... ok
test runtime::agent_summary::executor::tests::summary_runner_keeps_retrying_until_group_exit_is_confirmed ... ok
test runtime::agent_summary::executor::tests::summary_runner_distinguishes_valid_output_limit_and_fixed_failures ... ok
test runtime::agent_summary::executor::tests::summary_runner_keeps_typescript_model_names_and_effort_limits ... ok
test runtime::agent_summary::executor::tests::summary_runner_keeps_the_worker_while_a_real_group_member_is_exiting ... ok
test runtime::agent_summary::executor::tests::summary_runner_strips_inherited_pane_environment_from_both_real_children ... ok
test runtime::agent_summary::executor::tests::summary_runner_uses_only_the_bounded_codex_settings_and_current_auth ... ok
test runtime::agent_summary::executor::tests::summary_runner_reaps_real_process_groups_on_cancel_and_deadline ... ok

test result: ok. 9 passed; 0 failed; 0 ignored; 0 measured; 1175 filtered out; finished in 4.53s

$ /home/asaomaro/.cargo/bin/cargo fmt -- --check && git diff --check HEAD
smoke: pass (exit 0, 3 本)
```

## 未検証の範囲

Linuxで、導入済みのVOICEVOX CORE 0.17.1を使うトーク合成の範囲。再生と音声出力デバイス、デスクトップ画面、通常サーバー内の常駐管理、他OS、GPU、追加CORE、HTTP専用の合成は親T10.04の後続で扱う。環境依存の実CORE検証は `scripts/smoke --voice-python-worker` に含め、COREやモデルの導入先を公開しなくてよい既定smokeと分けた。
