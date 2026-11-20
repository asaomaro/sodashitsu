# 点検 — 担当ペインからの非対話コマンド

## タスク点検ログ

- T1の独立点検を受け、操作と実行IDを成功だけでなく、未送信・結果不明の拒否応答にも含める。型が違う拒否、操作・IDが違う拒否、バイト上限と双方それぞれの出力上限の超過を拒否する試験を追加した。再点検は指摘0件。関連Rustテストはペイン呼び出し9件、Bの文書4件、ローカル文書5件が通過し、サーバーのビルド確認も通過した。

- T2の独立点検では、保持ログイン・固定回線の失効とペインへの書き込みを同期すること、接続先の拒否も同じ公開条件で扱うこと、呼び出し側の解放後も物理回収まで枠を保持することの3件を指摘された。同期した公開と接続先の拒否の再検証を実装し、ログアウトによる実出力の抑止、物理切断による接続先の拒否の抑止、回収後の枠の再利用を実ペインで確認した。再点検は指摘0件。

- T3の独立点検を受け、Ctrl+Cでも元の期限を延長せず、開始の受付を受信していない場合は同じIDを照会してから停止する。両経路の回帰テストとヘルプの揃えを追加した。再点検は利用手順の軽微な指摘1件で、停止を送る条件を記載した。sodactlのRustテストは延べ76件が通過した。

- 横断点検の初回は、Bが既存の別入力を拒否しても、AのCLIが同じIDから以前の結果を取得または停止できることと、物理切断の試験が子の実行期限を超え得ることを指摘した。自動照会・停止に開始入力の照合を加え、切断後の回収時刻と新規開始拒否を検証する。
- 同じ失効と物理書き込みの境界をAからBの送信側にも適用した。保持ログイン、固定スコープと回線、muxとrunの順に同期し、失効が先に確定した場合は未送信として扱う。関連のないチャネルの通信は継続する。

### T2の負の対照

ペインへの書き込みをrunだけの確認に戻し、接続先の拒否を公開条件の外に戻した状態で対象のRustテストを再ビルドした。いずれも失敗し、復元したソースが元ファイルと一致することを `cmp` で確認した。

```text
running 2 tests

thread 'runtime::machines::scope::tests::machine_launch::operator_exec::actual_operator_exec_fences_submission_recovery_and_pane_publication' (1523874) panicked at crates/server/src/runtime/machines/scope/tests/machine_launch/operator_exec.rs:224:5:
assertion failed: status.parse_reply(&body) ==
    Some(local::Reply::Rejected(Failure::OutcomeUnknown))
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace

thread 'runtime::machines::scope::tests::machine_launch::operator_exec::actual_operator_exec_withholds_b_refusal_after_physical_disconnect' (1523875) panicked at crates/server/src/runtime/machines/scope/tests/machine_launch/operator_exec.rs:205:30:
B output reached A before the test could revoke the held login
test runtime::machines::scope::tests::machine_launch::operator_exec::actual_operator_exec_fences_submission_recovery_and_pane_publication ... FAILED
test runtime::machines::scope::tests::machine_launch::operator_exec::actual_operator_exec_withholds_b_refusal_after_physical_disconnect ... FAILED

failures:

failures:
    runtime::machines::scope::tests::machine_launch::operator_exec::actual_operator_exec_fences_submission_recovery_and_pane_publication
    runtime::machines::scope::tests::machine_launch::operator_exec::actual_operator_exec_withholds_b_refusal_after_physical_disconnect

test result: FAILED. 0 passed; 2 failed; 0 ignored; 0 measured; 834 filtered out; finished in 2.08s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

### T3の負の対照

Ctrl+Cで元の期限を上書きし、開始の受付確認前に停止を発行する形に戻して対象を再ビルドした。両テストが失敗し、復元後のソースが元ファイルと一致することを `cmp` で確認した。

```text
running 5 tests
test project_exec::linux::tests::exit_codes_preserve_the_reason_and_observation_is_successful ... ok
test project_exec::linux::tests::command_inputs_and_controls_are_bounded ... ok
test project_exec::linux::tests::a_wrong_identity_after_local_write_cannot_prove_non_submission ... ok

thread 'project_exec::linux::tests::interrupt_during_start_waits_for_settlement_then_cancels_once' (1578726) panicked at crates/sodactl/src/project_exec/linux/tests.rs:104:5:
assertion `left == right` failed
  left: [Start, Cancel, Status, Status, Status, Status]
 right: [Start, Status, Status, Status, Status, Cancel]
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
test project_exec::linux::tests::interrupt_during_start_waits_for_settlement_then_cancels_once ... FAILED

thread 'project_exec::linux::tests::accepted_at_either_observation_deadline_is_reported_unknown' (1578723) panicked at crates/sodactl/src/project_exec/linux/tests.rs:150:13:
assertion `left == right` failed
  left: 35s
 right: 21s
test project_exec::linux::tests::accepted_at_either_observation_deadline_is_reported_unknown ... FAILED

failures:

failures:
    project_exec::linux::tests::accepted_at_either_observation_deadline_is_reported_unknown
    project_exec::linux::tests::interrupt_during_start_waits_for_settlement_then_cancels_once

test result: FAILED. 3 passed; 2 failed; 0 ignored; 0 measured; 25 filtered out; finished in 0.00s

error: test failed, to rerun pass `-p sodactl --bin sodactl`
```

### T5の負の対照

入力照合を追加する前にビルドした製品で、同じIDに別コマンドを指定する実OpenSSH試験を実行した。前回の出力と終了値を返したため試験が失敗した。

```text
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/scripts/smoke_machine_operator_project_exec_a.py", line 408, in <module>
    main()
  File "/workspaces/sodashiitsu-rust/scripts/smoke_machine_operator_project_exec_a.py", line 385, in main
    exercise(aurl, atoken, astate, peer, workspace, rows, cwd)
  File "/workspaces/sodashiitsu-rust/scripts/smoke_machine_operator_project_exec_a.py", line 346, in exercise
    recover_lost_receipt(pane, cwd)
  File "/workspaces/sodashiitsu-rust/scripts/smoke_machine_operator_project_exec_a.py", line 221, in recover_lost_receipt
    repeated = pane.call(*start_args(f"/usr/bin/touch {different}", identity), code=1)
               ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
  File "/workspaces/sodashiitsu-rust/scripts/smoke_machine_operator_project_exec_a.py", line 137, in call
    return result(self.begin(*args, lose_receipt_after=lose_receipt_after), code)
           ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
  File "/workspaces/sodashiitsu-rust/scripts/smoke_machine_operator_project_exec_a.py", line 144, in result
    assert attempt["code"] == code and not attempt["proxy_errors"], attempt
           ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
AssertionError: {'code': 0, 'stdout': '{"exec_id":"3fc5e25b-813a-4b4c-81eb-f705943ae14d","result":{"code":0,"output":{"stderr":"","stderr_truncated":false,"stdout":"recovered","stdout_truncated":false},"status":"exited"}}\n', 'stderr': '', 'proxy_errors': []}
```

### T6の負の対照

物理書き込みの直前の認可だけ除いてmuxの対象試験を再ビルドした。事前確認後に失効したチャネルのバイトを送信して試験が失敗した。復元後の一致を `cmp` で確認した。

```text
running 1 test

thread 'runtime::bridge::mux::tests::authority_revocation_after_check_cannot_reach_the_physical_poll' (1625818) panicked at crates/server/src/runtime/bridge/mux/tests.rs:1042:5:
purged data never reached the physical send boundary
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
test runtime::bridge::mux::tests::authority_revocation_after_check_cannot_reach_the_physical_poll ... FAILED

failures:

failures:
    runtime::bridge::mux::tests::authority_revocation_after_check_cannot_reach_the_physical_poll

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 836 filtered out; finished in 0.00s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

## 独立最終レビュー R1

配布用 `0a64428` とRust283件、Node.js SDK14件、実プロセス5種のログを確認した。必須0件、推奨2件、軽微0件。SSHのロック順序に逆転は見つからなかった。

- [should] Aの枠が埋まり、停止を送信する前に混雑が返ると、Ctrl+C後の再照会だけが続く。送信前と確定した一時障害だけを、同じIDと開始入力の照合値で待機期限内に再試行する。
- [should] BのRust試験は、稼働中の子に対し異なる照合値で照会・停止をそれぞれ拒否し、子が生存することを確認している。これを実OpenSSHでも、コマンド、作業位置、期限を一項目ずつ変えて検証する。停止側の照合だけを外した負の対照を記録する。

## 独立最終レビュー R2

配布用 `af6a8d4` の修正差分、同じIDと照合値で確定未送信だけを再試行する中継契約、両SDKの実OpenSSHと双方の負の対照を照合した。現ラウンドの必須0件、推奨0件、軽微0件。ログと証跡のSHA-256も一致した。
