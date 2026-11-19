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

## 検証R1の差し戻し

ファイル公開の所有者が遅れた場合、呼び出し元も2秒を超えて待ち続け、AC4の時間上限を満たさなかった。実ファイルを公開した後、所有者の完了だけを止めて再現した。

```text
$ cargo test --offline --locked -p sodashitsu-server --lib followup_file_deadline_releases_waiter_while_the_private_file_stays_owned
Compiling sodashitsu-server v0.1.0 (/workspaces/sodashiitsu-rust/crates/server)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 49.56s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-server/2fa9c261db0529c7/out/sodashitsu_server-2fa9c261db0529c7)

running 1 test
test runtime::operator_requests::machine::tests::followup_file_deadline_releases_waiter_while_the_private_file_stays_owned ... FAILED

failures:

---- runtime::operator_requests::machine::tests::followup_file_deadline_releases_waiter_while_the_private_file_stays_owned stdout ----

thread 'runtime::operator_requests::machine::tests::followup_file_deadline_releases_waiter_while_the_private_file_stays_owned' (1467496) panicked at crates/server/src/runtime/operator_requests/machine/tests.rs:275:10:
the caller must return even when publication has not settled: Elapsed(())
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    runtime::operator_requests::machine::tests::followup_file_deadline_releases_waiter_while_the_private_file_stays_owned

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 785 filtered out; finished in 3.17s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

- 当初の隔離配布用コミット `d1609a4` ではRust 52件、Node.js 14件、実A/Bの追加指示・既存の起動依頼・標準入出力ブリッジが通過した。上の保存完了遅延は追加した再現試験で検出したため、時間上限を修正して同じ配布用検証をやり直す。 [生ログ](external-machine-operator-input-r1.log) [証跡](external-machine-operator-input-r1.json)

- 同じ修正中に、共有ストレージI/Oの2枠を保持すると回収が直ちに諦められ、作業ファイルが残ることも再現した。回収の所有を継続し、枠が空けば同じ帰属の実ファイルを回収する。

```text
$ cargo test --offline --locked -p sodashitsu-server --lib followup_file_cleanup_waits_for_transient_storage_capacity
Compiling sodashitsu-server v0.1.0 (/workspaces/sodashiitsu-rust/crates/server)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 38.41s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-server/2fa9c261db0529c7/out/sodashitsu_server-2fa9c261db0529c7)

running 1 test
test runtime::operator_requests::machine::tests::followup_file_cleanup_waits_for_transient_storage_capacity ... FAILED

failures:

---- runtime::operator_requests::machine::tests::followup_file_cleanup_waits_for_transient_storage_capacity stdout ----

thread 'runtime::operator_requests::machine::tests::followup_file_cleanup_waits_for_transient_storage_capacity' (1483881) panicked at crates/server/src/runtime/operator_requests/machine/tests.rs:320:5:
cleanup must remain owned while the storage pool is temporarily full
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    runtime::operator_requests::machine::tests::followup_file_cleanup_waits_for_transient_storage_capacity

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 786 filtered out; finished in 0.03s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

- 修正後は対象7件が通過した。公開後の完了を遅らせても呼び出し側は2秒で戻り、終了した所有者が同じ本文を消した。共有I/Oが一時的に満杯でも枠の解放後に元の本文を回収した。

## 検証R2の受け入れ

- 隔離作業ツリーの配布用 `c94e884` でRust 54件、Node.js SDK 14件、実A/Bの結合3種を確認し、失敗とスキップは0件。恒久設定52本は検証終了後に元のSHA-256へ戻った。対象の恒久入口は `./scripts/smoke --machine-operator`。 [生ログ](external-machine-operator-input-r2.log) [証跡](external-machine-operator-input-r2.json)
- AC1 — 現行の元Actor・アプリ・物理PJ・引受・同じAのrunと最初の会話を照合し、切断・差し替え・会話変更は拒否した。
- AC2 — 64KiBの本文はAの私用ファイルに保持した。通常入力と待機世代を照合し、両SDKの101バイトの固定の案内が一度ずつ実PTYに入った。
- AC3 — 全量・未記入・不明の区別を既存の追跡PTYとBの一回確定につなぎ、応答喪失と重複入力を拒否した。
- AC4 — 既存の起動枠を分け、通常入力を妨げず、本文所有を待つ側から切り離した。遅延時と共有枠の一時満杯、停止後の回収を確認した。
- AC5 — 実OpenSSHと実A/B、実PTY、実sodactl、Rust/Node.jsの拡張で、正規形式の待機報告の前後と両SDKの終端状態を確認した。

```text
smoke: pass (exit 0)
```

今回の配布用検証はLinux。待機は模擬Claudeが正規形式で報告し、実Claude Codeで通知が発生する条件は別途確認する。Codex、長時間と複数回の追加入力は親計画で追跡する。

## 最終レビューR1の修正検証

Linux実PTYのwriter試験35件とサーバーの対象9件が通過した。満杯のPTYを読み取り可能にする前に失効させると案内は0バイトで、直後の通常入力は実PTYへ届いた。writerの失効照合だけを無効化すると、失効済みの5バイトが実際に書き込まれた。

```text
$ cargo test --offline --locked -p sodashitsu-pty --features process --lib tracked_real_input_rechecks_permission_when_the_kernel_can_write_again
Compiling sodashitsu-pty v0.1.0 (/workspaces/sodashiitsu-rust/crates/pty)
warning: field `allowed` is never read
  --> crates/pty/src/linux/io.rs:23:9
   |
21 | pub(super) struct TrackedInput {
   |                   ------------ field in this struct
22 |     pub deadline: Instant,
23 |     pub allowed: Option<Box<dyn Fn() -> bool + Send + Sync>>,
   |         ^^^^^^^
   |
   = note: `#[warn(dead_code)]` (part of `#[warn(unused)]`) on by default

warning: `sodashitsu-pty` (lib test) generated 1 warning
    Finished `test` profile [unoptimized + debuginfo] target(s) in 1.28s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-pty/7ed6b940c7f15140/out/sodashitsu_pty-7ed6b940c7f15140)

running 1 test
test linux::tests::tracked_real_input_rechecks_permission_when_the_kernel_can_write_again ... FAILED

failures:

---- linux::tests::tracked_real_input_rechecks_permission_when_the_kernel_can_write_again stdout ----

thread 'linux::tests::tracked_real_input_rechecks_permission_when_the_kernel_can_write_again' (1542824) panicked at crates/pty/src/linux/mod.rs:596:9:
assertion `left == right` failed
  left: Written(5)
 right: Unwritten
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    linux::tests::tracked_real_input_rechecks_permission_when_the_kernel_can_write_again

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 34 filtered out; finished in 0.22s

error: test failed, to rerun pass `-p sodashitsu-pty --lib`
```

- 隔離作業ツリーの配布用 `fa82417` で、PTYのprocessあり・なしを含むRust 100件、Node.js SDK 14件、結合3種が通過した。失敗とスキップ0件。通常のPTYとSSHの経路も再検証した。 [生ログ](external-machine-operator-input-r3.log) [証跡](external-machine-operator-input-r3.json)

```text
smoke: pass (exit 0)
```
