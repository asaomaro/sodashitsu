# 検証記録: native server PTY

## T1
実HTTP create/input/read/Unicode/native queries/resize/idle同期/exit/start/delete、既存同一WSのdynamicstate、同UUID/currentconfig通常restart/明示startの2統合試験成功。server全体48 unique試験成功（lib12/auth17+6/bin1/panes2/runtime6/TLS4）、追加の実HTTP domain保存中disconnect/stop/lease試験1も成功しunion49。clippy全server/terminaltarget成功。

並行writer待合せとstarted取消後の排他、新規PTY callback result cold drop/cold ownerabort、unknown子結果のnamespace保持をprivate実IO unitで確認。output consumer喪失時はio_drained=falseを完全drainとして成功扱いしない。初回誤った期待による2失敗rawはt1-initial-owner-tests.txt、D5で訂正して成功。

WriterGate fail-fastをfix-onlyで戻す負対照、observerのstronglease所有だけをWeakへ変える負対照が再buildでexit101。fixturesは失敗判定前に必ずchild/IO回収。exact bytes/hash復元後に再build正exit0、raw negative-*-current.txt/t1-positive-*-current.txt/ownership-current-restoration.json。observer helper追加前の初回負対照rawも履歴として保持、現在の根拠はcurrent版。実行を他build/編集/reviewerと重ねていない。

## T1独立点検 R1修正
EOFで同期更新を確定せずFINAL_EOFが空白になるmust1件を実子で再現（t1-eof-before-tests.txt）。LiveSession.finish_inputとEOF確定を追加し、healthyな停止中残出力も反映する。fix-only EOF確定guardをrevert→再build101（negative-eof-sync.txt）→exactbytes/hash復元→再build0。eof-restoration.json/t1-positive-eof-sync.txt。fixturesはassert前に停止している。

T1 R2独立再点検ゼロ。EOF修正後lib13+panes3/両crate clippy成功、union server50 unique。T1の重要点検はR1 must1→R2ゼロ、raw/fix-only exact復元を保持。

## T2
境界の追加3試験を含むpanes6成功。認証/Origin/JSON/UUID/program/geometry/chunk/既起動409、失敗非mutation、screen512KiB観測413でpane/Runtime非fault、保存済64slot429と65slot起動拒否/auth未生成/非上書きを確認。union server53 unique。

release --serverでplain基礎とTLS workspace/PTY lifecycleを実証。TLS検証済みclientでcreate→dynamic CLI state→resize→分割して入力したprintfの実行結果行TLS_EXECUTED（入力echoでは一致しない）→stop/start→delete/dynamicstateを確認。全consumer check/clippy/fmt成功。新表面は既存--server内のTLS smokeに結線しconfig15入口を維持。raw t2-*参照。

## 受け入れ基準の判定
- AC1: pass — release HTTPS workspace/PTY lifecycleとdynamic HTTP/既存WS state、plain実fixture入出力。
- AC2: pass — Unicode/VT/query/idle・EOF sync、再読取りとauth/Origin/UUID/shape/geometry/chunk/queue/capacity/観測量正負。
- AC3: pass — 同UUID/currentconfig通常restart/explicitstart、spawn/current保存失敗非成功・不正/過容量非上書き。
- AC4: pass — callerabort中の実保存/stop/lease、cold spawn結果/ownerabort/unknown child namespace、Writer待合せ/取消、既存FD/完全reportと不完全非成功。
- AC5: pass — local taskcommit/scoped+全consumerstatic/重要点検修正再点検/cross/committed外部smoke。fresh finalへ。

## 起動確認
```text
smoke: 20261115-native-server-pty
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && ./scripts/smoke --auth
native auth smoke: pass (production auth, fresh/login/cookie/save/restart/reset/logout)
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && ./scripts/smoke --session
native session smoke: pass (fresh UUID/workspace/panes/split/group/focus/roundtrip/invalid-reference)
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && ./scripts/smoke --frames
native frame smoke: pass (file/hex, raw bytes, UUID/Unicode/BOM/errors; 15 invocations)
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && ./scripts/smoke --lines
native line smoke: pass (CRLF/BOM/invalid/partial/overflow/recovery; 7 invocations)
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && ./scripts/smoke --streams
native streams smoke: pass (UTF8/CRLF/BOM/chunk/overflow/recovery/logs/sanitize/EOF)
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && ./scripts/smoke --json
native JSON smoke: pass (standard Value/UTF8/integer/f64/roundtrip/duplicate/node/output limits)
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && ./scripts/smoke --rpc
native RPC smoke: pass (owned values/integer/Unicode/reply/notification/queue/limits/reset/stop)
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && ./scripts/smoke --state
native extension state smoke: pass (current schema/keys/roundtrip/enable/retention/strict reject)
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && ./scripts/smoke --registration
native registration smoke: pass (Node/native argv/main-view/views/permissions/defaults/roundtrip/strict reject)
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && ./scripts/smoke --trust
native trust smoke: pass (fingerprint/scope/key/approve/deny/previous/roundtrip/revoke/current schema)
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && ./scripts/smoke --config
config smoke: user/project/root/digest/approve/deny/revoke/disabled/reload/future preservation passed; no extension executed
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && ./scripts/smoke --controller
controller smoke: 2 explicit runtimes; hello, panes, features, errors, restart, screen-only disable and shutdown passed
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && ./scripts/smoke --launch
launch smoke: native, Node PATH resolution and explicit_shell shell; environment, argv, NDJSON and EOF passed
launch smoke: native, Node PATH resolution and explicit_shell shell; environment, argv, NDJSON and EOF passed
explicit custom runtime executed: True
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && ./scripts/smoke --terminal
native terminal smoke: Unicode, buffers/history, checkpoint/reset, owner/replica, complete strings, typed hints, real metrics/status and erase; finite session only
native live PTY smoke passed: Unicode/raw bytes, unique query owner, resize, backpressure/resume, idle synchronized deadline, exit/paused stop and all FD cleanup
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && ./scripts/smoke --server
native process smoke: serve/ready, CLI+HTTP+WebSocket login/session/state/logout/revocation, no-proxy, private current state, normal restart, offline rotation, duplicate ownership, SIGTERM, crash/restart, invalid nonoverwrite and LAN rejection: pass
native TLS process smoke passed: HTTPS/WSS, trust/hostname, Secure, CLI, revocation, bounded files, restart, stop, non-overwrite, authenticated native workspace/PTY lifecycle
smoke: pass (exit 0, 15 本)
```
committed6422bf1、cleanな既存外部worktreeを再利用、config exact復元はexternal-smoke-env.json。

## 失敗の証跡
初回owner試験（consumer喪失を完全drainと誤認、D5で試験期待を訂正、production判定は弱めない）:
```text
   Compiling sodashitsu-server v0.1.0 (/workspaces/sodashiitsu-rust/crates/server)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 6.09s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-server/0909f8977c698cc9/out/sodashitsu_server-0909f8977c698cc9)

running 11 tests
test auth::worker::tests::dropping_unpolled_worker_invalidates_owned_authority ... ok
test auth::state::worker_join_tests::aborted_cold_worker_is_not_reported_successful_by_later_joiners ... ok
test runtime::lifecycle::tests::login_window_and_fault_remain_bounded_and_sticky ... ok
test runtime::tls::tests::public_names_are_canonical_and_default_https_port_is_allowed ... ok
test runtime::tests::failed_manager_join_is_consumed_before_another_wait ... ok
test runtime::storage::tests::cancelled_io_keeps_process_lease_until_worker_settles ... ok
test auth::state::worker_join_tests::cancelled_join_waiter_preserves_worker_and_joins_storage_drop ... ok
test runtime::tests::disconnected_http_login_and_shutdown_keep_accepted_save_and_lease ... ok
test runtime::storage::tests::parallel_writers_wait_and_started_writer_cancellation_keeps_exclusion ... ok
test runtime::panes::owner::tests::aborted_pane_owner_stops_child_and_joins_independent_lease_owner ... FAILED
test runtime::panes::owner::tests::cold_result_drop_keeps_new_process_lease_until_independent_observer_settles ... FAILED

failures:

---- runtime::panes::owner::tests::aborted_pane_owner_stops_child_and_joins_independent_lease_owner stdout ----

thread 'runtime::panes::owner::tests::aborted_pane_owner_stops_child_and_joins_independent_lease_owner' (1345963) panicked at crates/server/src/runtime/panes/owner.rs:414:14:
called `Result::unwrap()` on an `Err` value: ShutdownIncomplete
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace

---- runtime::panes::owner::tests::cold_result_drop_keeps_new_process_lease_until_independent_observer_settles stdout ----

thread 'runtime::panes::owner::tests::cold_result_drop_keeps_new_process_lease_until_independent_observer_settles' (1345964) panicked at crates/server/src/runtime/panes/owner.rs:393:9:
assertion failed: complete(&report)


failures:
    runtime::panes::owner::tests::aborted_pane_owner_stops_child_and_joins_independent_lease_owner
    runtime::panes::owner::tests::cold_result_drop_keeps_new_process_lease_until_independent_observer_settles

test result: FAILED. 9 passed; 2 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.21s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```
独立点検で見つけたEOF不具合の再現:
```text
   Compiling sodashitsu-server v0.1.0 (/workspaces/sodashiitsu-rust/crates/server)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 5.17s
     Running tests/panes.rs (target/debug/build/sodashitsu-server/c06d2d6d984cac51/out/panes-c06d2d6d984cac51)

running 1 test
test immediate_child_eof_flushes_pending_synchronized_output_into_final_screen ... FAILED

failures:

---- immediate_child_eof_flushes_pending_synchronized_output_into_final_screen stdout ----

thread 'immediate_child_eof_flushes_pending_synchronized_output_into_final_screen' (1399942) panicked at crates/server/tests/panes.rs:309:5:
completed child lost pending synchronized output: "                                                                                                                                    "
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    immediate_child_eof_flushes_pending_synchronized_output_into_final_screen

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 2 filtered out; finished in 0.24s

error: test failed, to rerun pass `-p sodashitsu-server --test panes`
```
fix-only再build負対照はnegative-writer-wait-current.txt/negative-spawn-lease-current.txt/negative-eof-sync.txt。exact復元hashと再build正はownership-current-restoration.json/eof-restoration.jsonおよび対応positive raw。

## 未検証の穴
継続WS配信/sequence/描画用完全snapshot/Vue、agent/services/CLI-TUI/desktop、他OS/実LAN/正式性能/配布は親後続。HTTP terminalはvisible textだけでstream復元の完成ではない。cold consumer lossのIO完全drainや開始済みOS syscall強制中断を成功と偽装しない。旧Node/実稼働/実credential不変更。
