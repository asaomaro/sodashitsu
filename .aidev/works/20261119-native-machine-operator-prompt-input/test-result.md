# 検証 — 操作元Aの追加指示

- T1の専用コーデック11件とサーバーの対象14件が通過した。同じActor、runと指示ID、引渡し済み状態、同じ物理PJの確認を検証した。未引渡し、別の引受、照合待ち中のプロジェクト置換と元の名前に戻した後の再取得は拒否した。

- T2のサーバー対象5件が通過した。制御文字を含む64KiBの本文は0600のファイルに保存し、端末用の案内は生成名だけから作る。重複で上書きせず、リンクや作業先の再作成を拒否する。公開後に待つ側を取り消しても私用ファイルを回収した。

回収する所有者のDropだけを無効化すると、待機側を取り消した後の同じ検証でファイルが残り、期限切れとなった。

```text
running 1 test
test runtime::operator_requests::machine::tests::followup_file_cleanup_outlives_a_waiter_dropped_after_publication ... FAILED

failures:

---- runtime::operator_requests::machine::tests::followup_file_cleanup_outlives_a_waiter_dropped_after_publication stdout ----

thread 'runtime::operator_requests::machine::tests::followup_file_cleanup_outlives_a_waiter_dropped_after_publication' (1355959) panicked at crates/server/src/runtime/operator_requests/machine/tests.rs:245:6:
called `Result::unwrap()` on an `Err` value: Elapsed(())
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    runtime::operator_requests::machine::tests::followup_file_cleanup_outlives_a_waiter_dropped_after_publication

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 782 filtered out; finished in 3.03s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

- T3で実PTY、ローカルソケットと実ブリッジのPinを使った対象試験が通過した。同じ通常権限から、現行の待機を一度消費して固定の入力を全バイト書けた。通常入力後の古い待機、消費済みの世代、会話の更新、物理接続の停止を拒否した。

- T4の対象9件が通過した。実PTYへの一度の入力、Bへの結果返却、ファイルの回収、背景通信で通常ログインの最終利用時刻が変わらないことを確認した。

照合中の会話更新を無視する変更を入れると同じ回帰試験が失敗した。

```text
running 1 test
test runtime::machines::scope::tests::machine_launch::actual_prompt_pane_accepts_only_the_current_waiting_observation ... FAILED

failures:

---- runtime::machines::scope::tests::machine_launch::actual_prompt_pane_accepts_only_the_current_waiting_observation stdout ----

thread 'runtime::machines::scope::tests::machine_launch::actual_prompt_pane_accepts_only_the_current_waiting_observation' (1426417) panicked at crates/server/src/runtime/machines/scope/tests/machine_launch.rs:762:5:
assertion failed: matches!(in_flight.await.unwrap(), Err(Error::Conflict))
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    runtime::machines::scope::tests::machine_launch::actual_prompt_pane_accepts_only_the_current_waiting_observation

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 784 filtered out; finished in 0.09s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

背景通信で最終利用時刻を更新する変更を入れると同じ回帰試験が失敗した。

```text
running 1 test
test runtime::machines::scope::tests::machine_launch::actual_machine_launch_delivers_a_followup_only_when_the_current_agent_is_waiting ... FAILED

failures:

---- runtime::machines::scope::tests::machine_launch::actual_machine_launch_delivers_a_followup_only_when_the_current_agent_is_waiting stdout ----

thread 'runtime::machines::scope::tests::machine_launch::actual_machine_launch_delivers_a_followup_only_when_the_current_agent_is_waiting' (1426436) panicked at crates/server/src/runtime/machines/scope/tests/machine_launch.rs:1000:5:
assertion `left == right` failed
  left: Some(1795090397874)
 right: Some(1795090394876)
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    runtime::machines::scope::tests::machine_launch::actual_machine_launch_delivers_a_followup_only_when_the_current_agent_is_waiting

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 784 filtered out; finished in 3.12s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

- T5の開発ビルドでシステムOpenSSHと独立したA/Bを起動した。RustとNode.jsの実SDKごとに64 KiBを保持し、模擬Claudeが正規のsodactlフックで待機を報告すると、実PTYに101バイトの案内を一度だけ入力し、停止後に指示ファイルを回収した。

```json
{"scope": "actual A wait hooks, native PTY and OpenSSH to B SDKs", "actual_additional_input": [{"sdk": "rust", "notice_bytes": 101, "snapshot_bytes": 65536}, {"sdk": "node", "notice_bytes": 101, "snapshot_bytes": 65536}], "duplicate_input_denied": true, "staged_file_removed_after_stop": true}
```

- 全体点検修正後の対象9件が通過した。現在のrunと最初の会話の一致をHubで記録し、ポーリング間にA→B→Aと会話を切り替えても元の実行として追加入力を許可しない。変更を記録する代入だけを無効化すると試験に失敗した。

```text
Compiling sodashitsu-server v0.1.0 (/workspaces/sodashiitsu-rust/crates/server)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 41.30s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-server/2fa9c261db0529c7/out/sodashitsu_server-2fa9c261db0529c7)

running 1 test
test runtime::machines::scope::tests::machine_launch::actual_prompt_pane_accepts_only_the_current_waiting_observation ... FAILED

failures:

---- runtime::machines::scope::tests::machine_launch::actual_prompt_pane_accepts_only_the_current_waiting_observation stdout ----

thread 'runtime::machines::scope::tests::machine_launch::actual_prompt_pane_accepts_only_the_current_waiting_observation' (1458753) panicked at crates/server/src/runtime/machines/scope/tests/machine_launch.rs:773:5:
assertion failed: matches!(panes.prompt_agent(scope.clone()).await, Err(Error::Conflict))
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    runtime::machines::scope::tests::machine_launch::actual_prompt_pane_accepts_only_the_current_waiting_observation

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 784 filtered out; finished in 0.07s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```
