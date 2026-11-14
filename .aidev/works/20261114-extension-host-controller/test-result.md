# テスト結果: 拡張host controller

## 実行したもの
- 修正後 `cargo test --workspace --all-features`: 206 passed / 0 failed / 0 ignored。`workspace-tests.txt`に全出力。修正前205件の出力はt7-round1-workspace-tests.txt。
- workspace fmt/clippy（全features/targets、warnings拒否）、default featureなしcheck成功。rawはworkspace-fmt/clippy/default.txt。
- release全workspace/allfeatures/alltargets成功（workspace-release.txt）。外部detached worktreeの12 smoke成功（external-smoke.txt/env.json）、root設定のbytes復旧を確認。
- 原典HEAD/8source hash/追跡file cleanとcontroller oracleの再採取・全bytes一致。`oracle-regeneration.json`。100exit/28gate/36scope/20retry/1032UTC/display limits。

## 受け入れ基準ごとの判定
- AC1: pass — config/digest/approval/disabledのprepare前後のread、変更race、syncspawn fence、初回/再起動/実子32のtaskcheckと実子試験。
- AC2: pass — 同期prepare/handler gate中のstop、旧stopと新世代の決定的interleave、最後user Drop、worker2/closing slot、queue予算。child completeとwrite/worker残留観測を分ける。
- AC3: pass — 原典exit/retry、実stdout/stderr/rate、論理clockの5crashes、transient failclosed/保持root再検証、停止中60秒のclock活動0。
- AC4: pass — 原典scope36、scope revision/queued panes/action/reply最終再検査、owned callback再入回避、実Node/native release controller smoke。未移植serviceは未広告。
- AC5: pass — screen拒否/stale/approve/deny/revoke/disabled/enableの実store、missing root approved-only prune、実worker gate取消/timeout/孤立防止/残留観測。
- AC6: test pass — 全体tests/release/12外部smokeとtaskchecks/cross成功。最終reviewは次工程で実施する。

## 失敗の証跡
最終workspace test実行では失敗なし。coding中の初回不具合はt5-initial-tests.txt/t5-initial-poll-contention.txt、T1–T4の初回出力も同workのrawへ保持。修正後の負対照は以下の通り。各回はfixだけを戻して再buildし、終了後に元bytes/hashへ厳密復旧して正の試験に戻した。

### negative-maintenance-exit.txt

```text
   Compiling sodashitsu-extension-host v0.1.0 (/workspaces/sodashiitsu-rust/crates/extension-host)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 1.87s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-extension-host/48108f870f7257c8/out/sodashitsu_extension_host-48108f870f7257c8)

running 1 test

thread 'controller::runtime::maintenance_race_tests::reconcile_during_bad_line_cleanup_preserves_failure_reason_and_backoff' (2068923) panicked at crates/extension-host/src/controller/runtime.rs:1575:9:
assertion `left == right` failed
  left: Stopped
 right: BadLines
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
test controller::runtime::maintenance_race_tests::reconcile_during_bad_line_cleanup_preserves_failure_reason_and_backoff ... FAILED

failures:

failures:
    controller::runtime::maintenance_race_tests::reconcile_during_bad_line_cleanup_preserves_failure_reason_and_backoff

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 26 filtered out; finished in 4.01s

error: test failed, to rerun pass `-p sodashitsu-extension-host --lib`
```

### negative-root-retry.txt

```text
   Compiling sodashitsu-extension-host v0.1.0 (/workspaces/sodashiitsu-rust/crates/extension-host)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 2.29s
     Running tests/controller_runtime.rs (target/debug/build/sodashitsu-extension-host/f2189e17b5be90b7/out/controller_runtime-f2189e17b5be90b7)

running 1 test

thread 'failed_forced_root_resolution_stays_required_across_normal_maintenance' (2129908) panicked at crates/extension-host/tests/controller_runtime.rs:1218:5:
assertion failed: before_recovery.is_empty()
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
test failed_forced_root_resolution_stays_required_across_normal_maintenance ... FAILED

failures:

failures:
    failed_forced_root_resolution_stays_required_across_normal_maintenance

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 16 filtered out; finished in 2.01s

error: test failed, to rerun pass `-p sodashitsu-extension-host --test controller_runtime`
```

### negative-stopped-idle.txt

```text
   Compiling sodashitsu-extension-host v0.1.0 (/workspaces/sodashiitsu-rust/crates/extension-host)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 2.17s
     Running tests/controller_runtime.rs (target/debug/build/sodashitsu-extension-host/f2189e17b5be90b7/out/controller_runtime-f2189e17b5be90b7)

running 1 test

thread 'stopped_maintenance_has_no_periodic_clock_or_poll_activity' (2130612) panicked at crates/extension-host/tests/controller_runtime.rs:1254:5:
assertion `left == right` failed: stopped drivers must wait for start/last-drop notification
  left: 2
 right: 0
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
test stopped_maintenance_has_no_periodic_clock_or_poll_activity ... FAILED

failures:

failures:
    stopped_maintenance_has_no_periodic_clock_or_poll_activity

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 16 filtered out; finished in 0.00s

error: test failed, to rerun pass `-p sodashitsu-extension-host --test controller_runtime`
```

### negative-initial-poll.txt

```text
attempt 1
   Compiling sodashitsu-extension-host v0.1.0 (/workspaces/sodashiitsu-rust/crates/extension-host)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 2.34s
     Running tests/controller_runtime.rs (target/debug/build/sodashitsu-extension-host/f2189e17b5be90b7/out/controller_runtime-f2189e17b5be90b7)

running 1 test
test admission_counts_real_children_including_closing_at_32 ... ok

test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 16 filtered out; finished in 2.21s

attempt 2
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.01s
     Running tests/controller_runtime.rs (target/debug/build/sodashitsu-extension-host/f2189e17b5be90b7/out/controller_runtime-f2189e17b5be90b7)

running 1 test

thread 'admission_counts_real_children_including_closing_at_32' (2137315) panicked at crates/extension-host/tests/controller_runtime.rs:266:5:
assertion `left == right` failed
  left: 0
 right: 33
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
test admission_counts_real_children_including_closing_at_32 ... FAILED

failures:

failures:
    admission_counts_real_children_including_closing_at_32

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 16 filtered out; finished in 0.01s

error: test failed, to rerun pass `-p sodashitsu-extension-host --test controller_runtime`
```

T1–T4の負対照は`negative-snapshot-revoke.txt`、`negative-transient-disabled.txt`、`negative-stop-generation.txt`、`negative-stop-cut.txt`、`negative-drain-slot-release.txt`、`negative-reader-drain.txt`、`negative-final-scope.txt`を参照。初回poll開始順序の負対照は競合のため1回目pass/2回目fail。停止理由/root保持/停止idleの負対照はphase gate/論理clockによる決定的試験。

## 起動確認（smoke）
コミットa6fd879を外部detached worktree `/tmp/soda-controller-external-0moridra/worktree` で実行。rootのsmoke設定はfinallyで厳密復旧。生出力は次の通り。

```text
smoke: 20261114-extension-host-controller
$ cd /tmp/soda-controller-external-0moridra/worktree && ./scripts/smoke
smoke: release CLI file/hex, raw bytes, UTF-8/BOM and error contracts passed (9 invocations)
$ cd /tmp/soda-controller-external-0moridra/worktree && ./scripts/smoke --lines
smoke: release line CLI, UTF-8/BOM, partial EOF and 4 MiB bounds passed (9 invocations)
$ cd /tmp/soda-controller-external-0moridra/worktree && ./scripts/smoke --process
process smoke: 2 explicit runtimes, UTF-8, stderr and EOF cleanup passed
$ cd /tmp/soda-controller-external-0moridra/worktree && ./scripts/smoke --launch
launch smoke: native, Node PATH resolution and legacy shell; environment, argv, NDJSON and EOF passed
launch smoke: native, Node PATH resolution and legacy shell; environment, argv, NDJSON and EOF passed
explicit custom runtime executed: True
$ cd /tmp/soda-controller-external-0moridra/worktree && ./scripts/smoke --flow
flow smoke: 2 explicit runtimes, bounded queue, 600 notifications, dropped counts and EOF passed
$ cd /tmp/soda-controller-external-0moridra/worktree && ./scripts/smoke --contracts
contracts: structure/manifest links/synthetic inputs passed (578 rows, 1140 cases)
performance protocol/corpus: regeneration matches
$ cd /tmp/soda-controller-external-0moridra/worktree && ./scripts/smoke --requests
request smoke: 2 explicit runtimes, UTF8/length/JSON/UTF16/reset/sticky-stop and cleanup passed
$ cd /tmp/soda-controller-external-0moridra/worktree && ./scripts/smoke --input
input smoke: 2 explicit runtimes, real line pacing, UTF8/sanitized/tail logs, EOF and stop during rate wait passed
$ cd /tmp/soda-controller-external-0moridra/worktree && ./scripts/smoke --persist
persistence_smoke: read/lock/replace/cancel/pending/cleanup passed
persistence_smoke: release two-process read/modify/write passed
$ cd /tmp/soda-controller-external-0moridra/worktree && ./scripts/smoke --config
config smoke: user/project/root/digest/approve/deny/revoke/disabled/reload/future preservation passed; no extension executed
$ cd /tmp/soda-controller-external-0moridra/worktree && ./scripts/smoke --json-boundary
JSON boundary smoke: 2 explicit runtimes, 90 replies/notifications, budget failure, bad-line reset, LF and cleanup passed
$ cd /tmp/soda-controller-external-0moridra/worktree && ./scripts/smoke --controller
controller smoke: 2 explicit runtimes; hello, panes, features, errors, restart, screen-only disable and shutdown passed
smoke: pass (exit 0, 12 本)
```

## 未検証の穴（skip / 環境不足）
- 検証機はLinux x86_64/WSL2。Windows/macOS実機、formal RSS/CPU/OS資源比較、稼働stateへの適用は未実施。
- opt-in controller libraryとNoServices/信頼Ports境界まで。製品server/Vue/TUI、display/task/app/plugin等の実サービス、長時間処理の非同期制御経路、package配布は後続。親全体ACを部分成功で完了にしない。
- 既存state単一writer/協調lockと同UID差替競合/非協調者/OS syscall/信頼同期callbackの制約を継承する。追加上限による保守的拒否をdocs/compat.mdへ明記。
- StopReport.completeは子回収のみ。write ticket/ResourceUsageは別途観測する。ResourceUsageは診断sampleで原子的・永久的静止証明ではない。移行側で並行管理操作を禁止し完全停止手順を検証するT12は未完了。

## 独立最終review round1の再現

```text
running=31 over_limit=1 exited=1 children=31
```

32枠から正常終了で31へ減ってもOverLimit1が残る不具合。codingへ差戻して回帰を追加する。

## review round1修正の負対照と対象確認

```text
   Compiling sodashitsu-extension-host v0.1.0 (/workspaces/sodashiitsu-rust/crates/extension-host)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 2.11s
     Running tests/controller_runtime.rs (target/debug/build/sodashitsu-extension-host/f2189e17b5be90b7/out/controller_runtime-f2189e17b5be90b7)

running 1 test

thread 'normal_exit_reclaims_slot_for_over_limit_registration_without_restarting_exited_one' (2205391) panicked at crates/extension-host/tests/controller_runtime.rs:1356:5:
assertion `left == right` failed
  left: 31
 right: 32
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
test normal_exit_reclaims_slot_for_over_limit_registration_without_restarting_exited_one ... FAILED

failures:

failures:
    normal_exit_reclaims_slot_for_over_limit_registration_without_restarting_exited_one

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 17 filtered out; finished in 4.20s

error: test failed, to rerun pass `-p sodashitsu-extension-host --test controller_runtime`
```

```text
   Compiling sodashitsu-extension-host v0.1.0 (/workspaces/sodashiitsu-rust/crates/extension-host)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 1.95s
     Running tests/controller_runtime.rs (target/debug/build/sodashitsu-extension-host/f2189e17b5be90b7/out/controller_runtime-f2189e17b5be90b7)

running 1 test
test normal_exit_reclaims_slot_for_over_limit_registration_without_restarting_exited_one ... ok

test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 17 filtered out; finished in 4.22s

```

fix-only revertで31対32が失敗、元bytes/hash39817fdffa75fa4c5c9e4b32c18784b0d9d0b26c3a406d8c6cd9503eca829dcaへ厳密復旧後pass。関連runtime 18 passed/0failed、clippy成功。修正後の全workspace/external smokeと独立再reviewはこれから実施する。

## review修正後の全体再検証

206passed/0failed/0ignored、fmt/clippy/default/release成功。c22fee4の外部worktree `/tmp/soda-controller-external-7bfnlxw8/worktree` で12smoke成功、root設定bytes復旧。修正前のsmokeはround1-external-smoke.txt/env.jsonへ保持。

```text
smoke: 20261114-extension-host-controller
$ cd /tmp/soda-controller-external-7bfnlxw8/worktree && ./scripts/smoke
smoke: release CLI file/hex, raw bytes, UTF-8/BOM and error contracts passed (9 invocations)
$ cd /tmp/soda-controller-external-7bfnlxw8/worktree && ./scripts/smoke --lines
smoke: release line CLI, UTF-8/BOM, partial EOF and 4 MiB bounds passed (9 invocations)
$ cd /tmp/soda-controller-external-7bfnlxw8/worktree && ./scripts/smoke --process
process smoke: 2 explicit runtimes, UTF-8, stderr and EOF cleanup passed
$ cd /tmp/soda-controller-external-7bfnlxw8/worktree && ./scripts/smoke --launch
launch smoke: native, Node PATH resolution and legacy shell; environment, argv, NDJSON and EOF passed
launch smoke: native, Node PATH resolution and legacy shell; environment, argv, NDJSON and EOF passed
explicit custom runtime executed: True
$ cd /tmp/soda-controller-external-7bfnlxw8/worktree && ./scripts/smoke --flow
flow smoke: 2 explicit runtimes, bounded queue, 600 notifications, dropped counts and EOF passed
$ cd /tmp/soda-controller-external-7bfnlxw8/worktree && ./scripts/smoke --contracts
contracts: structure/manifest links/synthetic inputs passed (578 rows, 1140 cases)
performance protocol/corpus: regeneration matches
$ cd /tmp/soda-controller-external-7bfnlxw8/worktree && ./scripts/smoke --requests
request smoke: 2 explicit runtimes, UTF8/length/JSON/UTF16/reset/sticky-stop and cleanup passed
$ cd /tmp/soda-controller-external-7bfnlxw8/worktree && ./scripts/smoke --input
input smoke: 2 explicit runtimes, real line pacing, UTF8/sanitized/tail logs, EOF and stop during rate wait passed
$ cd /tmp/soda-controller-external-7bfnlxw8/worktree && ./scripts/smoke --persist
persistence_smoke: read/lock/replace/cancel/pending/cleanup passed
persistence_smoke: release two-process read/modify/write passed
$ cd /tmp/soda-controller-external-7bfnlxw8/worktree && ./scripts/smoke --config
config smoke: user/project/root/digest/approve/deny/revoke/disabled/reload/future preservation passed; no extension executed
$ cd /tmp/soda-controller-external-7bfnlxw8/worktree && ./scripts/smoke --json-boundary
JSON boundary smoke: 2 explicit runtimes, 90 replies/notifications, budget failure, bad-line reset, LF and cleanup passed
$ cd /tmp/soda-controller-external-7bfnlxw8/worktree && ./scripts/smoke --controller
controller smoke: 2 explicit runtimes; hello, panes, features, errors, restart, screen-only disable and shutdown passed
smoke: pass (exit 0, 12 本)
```
