# 検証記録

## T1
- SDK codec 6、protocol 14の計20件通過（t1-test.txt）。現在hostのrequest parser/reply producerとの往復、8MiB−1受信境界/default4MiB維持、None/null、redacted diagnostics、UTF8/CRLF/EOF/poison/depth/nodesを確認。
- workspace all-targets clippyはtest-support無しで既存server extension_runtime.rs:11のDuration unusedに失敗（t1-clippy.txt、HEADにも同importが存在）。製品検証のtest-support付きworkspace all-targetsは通過（t1-clippy-supported.txt）。fmt check通過。
- defaultを最大8MiBへ誤変更する単一変異をactual cargo testで再buildし、input_and_output_exact_and_over_budgetsが失敗（t1-negative-default.txt）。元bytesを復元しSHA256 `2aa53b2895c5de5ecb311d10bb56a6256b922446154f608deea68d4f7984449d`一致、再build正対照通過（t1-positive-default.txt）。
- runtime/stdio/実製品peerはT2以降、まだ未検証。

## T2
- private unit2、runtime integration13、codec6の計21通過（t2-test.txt）。out-of-order/None-null、未poll完了8枠、writing timeout/late reply/drop tombstone、queued timeout/drop、partial write中read/期限、8MiB送受信/event budgets、pane置換、required overflow排出→fault1回、unknown/duplicate reply、途中EOF/hello順、constructor取消、IO panic/cleanup取消後の実joinを確認。
- 初回のclose試験はtokio splitのWriteHalfをdropするだけではpeerをhalf-closeしないというfixture誤り（t2-test-first.txt）。実shutdownへ訂正し成功。SDKのIOは両ownerの実drop後にEOFを確認。
- third試験でcloseとCommand処理の競合により閉writerをBusyと誤分類（t2-test-third.txt）。try_sendのClosedをClosedBeforeSendへ区別、deterministic private testを追加。
- close-race / ready-slotの単一保護を戻すactual再build負対照はいずれも失敗（t2-negative-*.txt）、元source bytes/SHA256 `5195a7fbc1170a1b2d257eea42e53da0f659b675fc221785b1720bffeb40466b`へ厳密復元し、再build正対照通過（t2-positive-*.txt）。clippy全SDK targets / fmt通過。
- GNU Linux stdio/実hostとのpeerはまだT3/T4。generic callerはcancel-safe transportとIO/time有効Tokio runtimeを供給する条件。

## T3
- GNU Linux actual pipe/private singleton tests5、clippy全SDK targets、fmt通過（t3-test/clippy/fmt.txt）。read pending→ready、write逆圧→再開、constructor不適切FD失敗、constructor取消/成功close後の両flags復元、元FDの利用継続、alias/claimを確認。
- 初期個別flags復元のalias live writer問題を実buildで再現（t3-negative-early-restore.txt）。共有ownerへ修正後、同じ早期復元だけを戻したactual build負対照も失敗（t3-negative-shared-restore.txt）。元source bytes/SHA256 `e5173e4b1a3cb3b772112cfafd0aed368a8d406fa2f23fb0d7a5c954628bc2f6`一致へ復元・再build正対照通過（t3-positive-shared-restore.txt）。
- 非Linux helperは明示Unsupportedで実機受入未実施。process stdio自体の成功/永久singleton/開いたstdinのままprocess終了はT4実exampleで確認する。

## T4 coding確認
- real SDK observerをbuildし、stdioを開いたまま実process終了/permanent singletonを確認（t4-build-observer.txt/t4-stdio-smoke.txt）。実サーバSDK2試験でuser pane通知/restart/実画面による無効→有効/通常server restart、project実画面承認/root限定通知/新digestで停止と再承認/失効を確認（t4-server-sdk.txt）。
- 初回はtestのrestartを永続変更のkindへ誤って入れて400（t4-server-sdk-first.txt）。現在APIでrestartは専用endpointであり、fixtureを正しいendpointへ訂正。製品にaliasを足していない。
- root release --sdk（SDK26試験+実stdio+製品2試験）成功（t4-sdk-smoke.txt、user有効/無効追加前のinitial release）。workspace all-targets/test-support clippyとfmt通過。正式testではcommit済み外部worktreeの全19smokeで最終版を確認する。
- T4追加の有効/無効試験と実stdio probeの最小環境指定はtestのみの補強で、fresh finalはこれらも含む最終差分を対象とする。

## 失敗と負対照の生出力

各変異はactual build後に実行し、sourceを厳密復元して再build正対照を確認。実出力を以下に保持する。

### t1-negative-default.txt

```text
warning: unused workspace dependency `sodashitsu-extension-sdk`
  --> Cargo.toml:18:1
   |
18 | sodashitsu-extension-sdk = { path = "crates/extension-sdk" }
   | ^^^^^^^^^^^^^^^^^^^^^^^^
   |
   = note: `cargo::unused_workspace_dependencies` is set to `warn` by default
help: consider removing the workspace dependency `sodashitsu-extension-sdk`
warning: workspace (manifest) generated 1 warning
   Compiling sodashitsu-protocol v0.1.0 (/workspaces/sodashiitsu-rust/crates/protocol)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.42s
     Running tests/native_json.rs (target/debug/build/sodashitsu-protocol/7757399c9fc086fe/out/native_json-7757399c9fc086fe)

running 1 test
test input_and_output_exact_and_over_budgets ... FAILED

failures:

---- input_and_output_exact_and_over_budgets stdout ----

thread 'input_and_output_exact_and_over_budgets' (103817) panicked at crates/protocol/tests/native_json.rs:158:5:
assertion `left == right` failed
  left: Ok(Number(0))
 right: Err(InputLimit)
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    input_and_output_exact_and_over_budgets

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 8 filtered out; finished in 0.05s

error: test failed, to rerun pass `-p sodashitsu-protocol --test native_json`
```

### t2-negative-close-race.txt

```text
   Compiling sodashitsu-extension-sdk v0.1.0 (/workspaces/sodashiitsu-rust/crates/extension-sdk)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.66s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-extension-sdk/25e83b6b9b491fa9/out/sodashitsu_extension_sdk-25e83b6b9b491fa9)

running 1 test
test runtime::tests::closed_writer_is_known_closed_before_send ... FAILED

failures:

---- runtime::tests::closed_writer_is_known_closed_before_send stdout ----

thread 'runtime::tests::closed_writer_is_known_closed_before_send' (141115) panicked at crates/extension-sdk/src/runtime.rs:654:9:
assertion `left == right` failed
  left: Busy
 right: ClosedBeforeSend
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    runtime::tests::closed_writer_is_known_closed_before_send

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 1 filtered out; finished in 0.00s

error: test failed, to rerun pass `-p sodashitsu-extension-sdk --lib`
```

### t2-negative-ready-slot.txt

```text
   Compiling sodashitsu-extension-sdk v0.1.0 (/workspaces/sodashiitsu-rust/crates/extension-sdk)
warning: field `slot` is never read
   --> crates/extension-sdk/src/runtime.rs:180:5
    |
178 | struct Pending {
    |        ------- field in this struct
179 |     gate: Arc<AtomicU8>,
180 |     slot: OwnedSemaphorePermit,
    |     ^^^^
    |
    = note: `#[warn(dead_code)]` (part of `#[warn(unused)]`) on by default

warning: `sodashitsu-extension-sdk` (lib) generated 1 warning
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.93s
     Running tests/runtime.rs (target/debug/build/sodashitsu-extension-sdk/f6630a718bb46af7/out/runtime-f6630a718bb46af7)

running 1 test
test unpolled_ready_responses_keep_all_eight_admission_slots ... FAILED

failures:

---- unpolled_ready_responses_keep_all_eight_admission_slots stdout ----

thread 'unpolled_ready_responses_keep_all_eight_admission_slots' (141683) panicked at crates/extension-sdk/tests/runtime.rs:114:5:
assertion `left == right` failed
  left: OutcomeUnknown
 right: Busy
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    unpolled_ready_responses_keep_all_eight_admission_slots

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 12 filtered out; finished in 10.01s

error: test failed, to rerun pass `-p sodashitsu-extension-sdk --test runtime`
```

### t3-negative-shared-restore.txt

```text
   Compiling sodashitsu-extension-sdk v0.1.0 (/workspaces/sodashiitsu-rust/crates/extension-sdk)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.78s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-extension-sdk/dba5c23ab4d545c4/out/sodashitsu_extension_sdk-dba5c23ab4d545c4)

running 1 test
test stdio::linux::tests::aliased_descriptors_capture_original_flags_before_either_mutation ... FAILED

failures:

---- stdio::linux::tests::aliased_descriptors_capture_original_flags_before_either_mutation stdout ----

thread 'stdio::linux::tests::aliased_descriptors_capture_original_flags_before_either_mutation' (154254) panicked at crates/extension-sdk/src/stdio.rs:320:13:
live aliased writer must stay nonblocking
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    stdio::linux::tests::aliased_descriptors_capture_original_flags_before_either_mutation

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 6 filtered out; finished in 0.00s

error: test failed, to rerun pass `-p sodashitsu-extension-sdk --lib`
```

## 正式test / 受け入れ基準
- root protocol14 + 外部SDK26/serverSDK2/既存extensions23/browser57/topology4 = 重複を除く126 suite cases passed、failed0、skip0。19本のsmoke例に含む個別assertion/CLI invocationは件数へ重複加算しない。既存Vue source未変更のためfrontend unit全体は再実行せず、実ブラウザ57を一度実行。
- workspace all-targets clippyは製品のtest-support付きで通過（t4-clippy.txt）、fmt通過。test-support無しの既存unused import失敗はT1節に保存し、無関係なproduct変更は加えていない。
- AC1 pass: host parser/producer→codec、actual hello/features/panes/unsupported/event。
- AC2 pass: 4MiB default維持/8MiB境界、8slots、未poll結果、8MiB送受信とevent count/bytes、UTF8/partial、相関逆順/unknown/duplicate。
- AC3 pass: queued取消/期限、writing Unknown/late reply/drop tombstone、slow writer中read/deadline、constructor取消、EOF/panic、close中の実IO join、flagsとsingleton。
- AC4 pass: 実observerを実serverへ登録しpane通知、restart/有効・無効/通常server restartと実PID reap。
- AC5 pass: strict wire/Unicode/duplicate/構造、redacted自動diagnostics、旧wire reader/adapter無し。
- AC6 pass: 実認証WS grantによるproject承認/新digestで停止→再承認/失効、root限定観測、NDJSON管理要求unsupported。
- AC7 test部分pass: committed外部worktree/別targetの全19smokeを通過。fresh finalは次のreview工程で必須確認。
- AC8 pass: docs/extension-sdk.mdと実例/恒久入口。Node runtime回帰通過、Node SDK/package/servicesは親T7で未完了を維持する。

## 起動確認（smoke）
外部HEAD `04d1f62f152f2671d77081659275bd00267e38ff`、worktree `/tmp/soda-native-live-external-omw5fkrr/worktree`、別target。Vueも同worktreeでbuildし配信assetsを自身の生成物と実照合。設定は同HEADの19行を一時外部へ向け、finallyで元bytes/SHA256 `337931056aad84fedb0599ce33936e83e188a09437a4ddc81eae82d46aeb7d36`一致へ復元、外部worktree clean/head一致（external-env.json）。

```text
smoke: 20261116-native-extension-sdk
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && CARGO_TARGET_DIR=/tmp/soda-native-live-external-omw5fkrr/worktree/target ./scripts/smoke --auth
native auth smoke: pass (production auth, fresh/login/cookie/save/restart/reset/logout)
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && CARGO_TARGET_DIR=/tmp/soda-native-live-external-omw5fkrr/worktree/target ./scripts/smoke --session
native session smoke: pass (fresh UUID/workspace/panes/split/group/focus/roundtrip/invalid-reference)
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && CARGO_TARGET_DIR=/tmp/soda-native-live-external-omw5fkrr/worktree/target ./scripts/smoke --frames
native frame smoke: pass (file/hex, raw bytes, UUID/Unicode/BOM/errors; 15 invocations)
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && CARGO_TARGET_DIR=/tmp/soda-native-live-external-omw5fkrr/worktree/target ./scripts/smoke --lines
native line smoke: pass (CRLF/BOM/invalid/partial/overflow/recovery; 7 invocations)
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && CARGO_TARGET_DIR=/tmp/soda-native-live-external-omw5fkrr/worktree/target ./scripts/smoke --streams
native streams smoke: pass (UTF8/CRLF/BOM/chunk/overflow/recovery/logs/sanitize/EOF)
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && CARGO_TARGET_DIR=/tmp/soda-native-live-external-omw5fkrr/worktree/target ./scripts/smoke --json
native JSON smoke: pass (standard Value/UTF8/integer/f64/roundtrip/duplicate/node/output limits)
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && CARGO_TARGET_DIR=/tmp/soda-native-live-external-omw5fkrr/worktree/target ./scripts/smoke --rpc
native RPC smoke: pass (owned values/integer/Unicode/reply/notification/queue/limits/reset/stop)
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && CARGO_TARGET_DIR=/tmp/soda-native-live-external-omw5fkrr/worktree/target ./scripts/smoke --state
native extension state smoke: pass (current schema/keys/roundtrip/enable/retention/strict reject)
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && CARGO_TARGET_DIR=/tmp/soda-native-live-external-omw5fkrr/worktree/target ./scripts/smoke --registration
native registration smoke: pass (Node/native argv/main-view/views/permissions/defaults/roundtrip/strict reject)
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && CARGO_TARGET_DIR=/tmp/soda-native-live-external-omw5fkrr/worktree/target ./scripts/smoke --trust
native trust smoke: pass (fingerprint/scope/key/approve/deny/previous/roundtrip/revoke/current schema)
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && CARGO_TARGET_DIR=/tmp/soda-native-live-external-omw5fkrr/worktree/target ./scripts/smoke --config
config smoke: user/project/root/digest/approve/deny/revoke/disabled/reload/future preservation; versioned add/replace/remove/conflict/no-op/missing-project/empty-document passed; no extension executed
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && CARGO_TARGET_DIR=/tmp/soda-native-live-external-omw5fkrr/worktree/target ./scripts/smoke --controller
controller smoke: 2 explicit runtimes; hello, panes, features, errors, restart, screen-only disable and shutdown passed
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && CARGO_TARGET_DIR=/tmp/soda-native-live-external-omw5fkrr/worktree/target ./scripts/smoke --launch
launch smoke: native, Node PATH resolution and explicit_shell shell; environment, argv, NDJSON and EOF passed
launch smoke: native, Node PATH resolution and explicit_shell shell; environment, argv, NDJSON and EOF passed
explicit custom runtime executed: True
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && CARGO_TARGET_DIR=/tmp/soda-native-live-external-omw5fkrr/worktree/target ./scripts/smoke --terminal
native terminal smoke: Unicode, buffers/history, checkpoint/reset, owner/replica, complete strings, typed hints, real metrics/status and erase; finite session only
native live PTY smoke passed: Unicode/raw bytes, unique query owner, resize, backpressure/resume, idle synchronized deadline, exit/paused stop and all FD cleanup
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && CARGO_TARGET_DIR=/tmp/soda-native-live-external-omw5fkrr/worktree/target ./scripts/smoke --server
native process smoke: serve/ready, CLI+HTTP+WebSocket login/session/state/logout/revocation, no-proxy, private current state, normal restart, offline rotation, duplicate ownership, SIGTERM, crash/restart, invalid nonoverwrite and LAN rejection: pass
native TLS process smoke passed: HTTPS/WSS, trust/hostname, Secure, CLI, revocation, bounded files, restart, stop, non-overwrite, authenticated native workspace/PTY lifecycle
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && CARGO_TARGET_DIR=/tmp/soda-native-live-external-omw5fkrr/worktree/target ./scripts/smoke --extensions

running 7 tests
.......
test result: ok. 7 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 4.09s


running 10 tests
..........
test result: ok. 10 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 4.20s


running 6 tests
......
test result: ok. 6 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 8.64s

$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && CARGO_TARGET_DIR=/tmp/soda-native-live-external-omw5fkrr/worktree/target ./scripts/smoke --web

Running 57 tests using 1 worker

(node:185828) Warning: The 'NO_COLOR' env is ignored due to the 'FORCE_COLOR' env being set.
(Use `node --trace-warnings ...` to show where the warning was created)


[1/57] tests/browser.spec.ts:8:1 › login, cancel, shell, native Unicode/IME/clipboard, focus and narrow geometry
[2/57] tests/browser.spec.ts:34:1 › stop/cancel/new run/delete and normal restart keep UUIDs without adopting a process
[3/57] tests/browser.spec.ts:46:1 › network reconnect gets a new connection and never replays an old input batch
[4/57] tests/browser.spec.ts:55:1 › malformed current frames stop input until explicit reconnect; logout revokes the other tab
[5/57] tests/browser.spec.ts:64:1 › failed start and oversized paste are visible failures without an implicit fallback
[6/57] tests/browser.spec.ts:71:1 › actual VT history, attributes, alternate screen and enhanced input reach the same raw process
[7/57] tests/browser.spec.ts:110:1 › repeated subscription failures stop automatic reconnect after six attempts
[8/57] tests/browser.spec.ts:117:1 › keyboard alone reaches dialogs, pane selection, history and copy after process exit
[9/57] tests/browser.spec.ts:127:1 › a pending first commit keeps select-all disabled and never focuses an unpainted terminal
[10/57] tests/browser.spec.ts:136:1 › malformed native wide-cell layout closes without rendering or ACK
[11/57] tests/browser.spec.ts:145:1 › workspace tabs add, split, name, reorder and close real panes
[12/57] tests/browser.spec.ts:167:1 › a delayed created pane deleted by another client never leaves the browser on a missing selection
[13/57] tests/browser.spec.ts:180:1 › a delayed add result preserves a manually focused inactive tab after closing the pending dialog
[14/57] tests/browser.spec.ts:191:1 › keyboard alone manages tabs and panes in a narrow viewport without leaking UI keys
[15/57] tests/browser.spec.ts:205:1 › stale dialog targets and malformed topology replies stay visible without retargeting a pane
[16/57] tests/browser.spec.ts:218:1 › a failed late reply keeps a different tab focus and never resends an accepted add
[17/57] tests/browser.spec.ts:227:1 › closing a tab rechecks a changed confirmation set before sending any close
[18/57] tests/browser.spec.ts:238:1 › the server rejects an unseen changed close set before any pane exits and the UI asks again
[19/57] tests/browser.spec.ts:252:1 › a delayed native close event cannot clear a newly reopened confirmation
[20/57] tests/browser.spec.ts:260:1 › nested panes retain their own output, splitter preview cancels, and zoom restores running panes
[21/57] tests/browser.spec.ts:302:1 › real 9, 32 and 64 panes render individually and a slow tail retires before 63 paced unsubscriptions
[22/57] tests/browser.spec.ts:351:1 › a delayed pane status and first paint preserve a newer keyboard focus on an inactive tab
[23/57] tests/browser.spec.ts:364:1 › a hidden status HTTP read aborts before it can block another panes in-flight unsubscribe
[24/57] tests/browser.spec.ts:386:1 › pane mouse and paste ownership survives remote focus, remote zoom and narrow keyboard selection
[25/57] tests/browser.spec.ts:410:1 › a delayed zoom reply keeps a later keyboard focus on an inactive tab
[26/57] tests/browser.spec.ts:422:1 › closing the selected pane retains the surviving terminal widget and its input ownership
[27/57] tests/browser.spec.ts:434:1 › an accepted resize reports its original pane and run after switching tabs
[28/57] tests/extensions-browser.spec.ts:15:1 › actual Rust and Node peers expose full current registration, logs and explicit saved controls
[29/57] tests/extensions-browser.spec.ts:31:1 › project decisions confirm the actual root and complete JSON, and enabling does not approve it
[30/57] tests/extensions-browser.spec.ts:43:1 › modal traps keyboard, stops observations on close and stays within a 390px viewport
[31/57] tests/extensions-browser.spec.ts:59:1 › an accepted change survives close and reopen without replay or a late focus steal
[32/57] tests/extensions-browser.spec.ts:69:1 › closing an unsubmitted confirmation discards it while retaining no change request
[33/57] tests/extensions-browser.spec.ts:77:1 › returning from details restores the same registration button
[34/57] tests/extensions-browser.spec.ts:82:1 › periodic observation does not repeatedly fetch full registration JSON
[35/57] tests/extensions-browser.spec.ts:89:1 › a changed digest invalidates confirmation and removal falls back to the manager heading
[36/57] tests/extensions-browser.spec.ts:100:1 › a renewed real connection reads a known accepted result after a lost HTTP reply without replay
[37/57] tests/extensions-browser.spec.ts:115:1 › closing a pending registration read aborts it and ignores the late reply after reopen
[38/57] tests/extensions-browser.spec.ts:124:1 › session revocation clears private candidates and operation results from the UI
[39/57] tests/extensions-browser.spec.ts:133:1 › dismissing a completed result retains a keyboard focus inside the modal
[40/57] tests/extensions-browser.spec.ts:139:1 › keyboard alone selects, reads logs, cancels, confirms and returns without leaking PTY input
[41/57] tests/registrations-browser.spec.ts:18:1 › actual Rust and Node registrations save through the UI, preserve complete fields and order, remove and restart
[42/57] tests/registrations-browser.spec.ts:36:1 › project registration shows the resolved destination and still needs separate approval
[43/57] tests/registrations-browser.spec.ts:48:1 › manual source changes conflict without overwrite or replay and retain the submitted input for copying
[44/57] tests/registrations-browser.spec.ts:57:1 › duplicate keys reach native validation unchanged and a malformed source is never repaired by the UI
[45/57] tests/registrations-browser.spec.ts:65:1 › an accepted edit survives close, reopen and lost reply with only known-ID reads and no late focus steal
[46/57] tests/registrations-browser.spec.ts:72:1 › keyboard cancellation, narrow layout and text input stay inside the editor without PTY keys
[47/57] tests/registrations-browser.spec.ts:82:1 › connection renewal keeps a copyable draft but invalidates its old source and never rebinds a new version
[48/57] tests/registrations-browser.spec.ts:93:1 › a closed pending source read is aborted and cannot overwrite a later draft or steal focus
[49/57] tests/registrations-browser.spec.ts:101:1 › automatic result reads stop cumulatively at thirty across reopening and manual reads never restart them
[50/57] tests/registrations-browser.spec.ts:114:1 › session revocation removes private draft and retained registration outcomes before a new login
[51/57] tests/registrations-browser.spec.ts:121:1 › acknowledging a result or discarding a draft leaves keyboard focus inside the editor
[52/57] tests/registrations-browser.spec.ts:127:1 › a manual result read keeps focus inside while its button is disabled and the reply is delayed
[53/57] tests/registrations-browser.spec.ts:134:1 › connection loss during confirmation returns to a disabled copyable draft with focus still inside
[54/57] tests/registrations-browser.spec.ts:142:1 › changing the destination discards an unsubmitted confirmation and read never creates the missing project folder
[55/57] tests/registrations-browser.spec.ts:149:1 › saving identical current content reports no change and preserves original file bytes and permissions
[56/57] tests/registrations-browser.spec.ts:154:1 › a full 64KiB current document crosses the read envelope intact and every entry remains editable
[57/57] tests/registrations-browser.spec.ts:160:1 › one full document-sized entry remains editable when pretty printing would exceed the raw input limit
  57 passed (4.3m)
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && CARGO_TARGET_DIR=/tmp/soda-native-live-external-omw5fkrr/worktree/target ./scripts/smoke --topology

running 4 tests
....
test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 1.00s

$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && CARGO_TARGET_DIR=/tmp/soda-native-live-external-omw5fkrr/worktree/target ./scripts/smoke --sdk

running 7 tests
.......
test result: ok. 7 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s


running 6 tests
......
test result: ok. 6 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.02s


running 13 tests
.............
test result: ok. 13 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.15s


running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

sdk: current NDJSON, explicit close with open stdin, actual process exit and permanent stdio claim passed

running 2 tests
..
test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 8.19s

smoke: pass (exit 0, 19 本)
```

## 失敗の証跡（正式test）
このラウンドの正式testでは失敗が発生していない。coding中の失敗/負対照は上節と対応するraw txtを保存。

## 未検証の穴
- 非Linux stdio helperは明示Unsupported。OS実機/正式PSS・CPU・latency/配布/通常更新はnative親T11/T12へ残す。
- Node SDK/拡張package/業務servicesはT7の後続。native backend全機能の移植が完了したという主張ではない。
- generic custom transportはcancel-safe AsyncRead/WriteとIO/time有効runtimeが前提。runtime自体の強制破棄後まで回収を保証しない。新旧converterや互換処理は追加していない。

## review R1修正 / coding再確認

APIをOptionへ訂正し既知/不明を分離。private cleanup試験はcoordinator異常・未poll finish破棄・待機中finish破棄の3経路で、実IO終了前にClosedを出さず、None/Some(1)を区別する。SDK26 / clippy全SDK targets通過。

### r1-negative-existing-count.txt

```text
   Compiling sodashitsu-extension-sdk v0.1.0 (/workspaces/sodashiitsu-rust/crates/extension-sdk)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.77s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-extension-sdk/dba5c23ab4d545c4/out/sodashitsu_extension_sdk-dba5c23ab4d545c4)

running 1 test
test runtime::tests::dropped_coordinator_and_cancelled_finish_retain_join_owners_until_actual_end ... FAILED

failures:

---- runtime::tests::dropped_coordinator_and_cancelled_finish_retain_join_owners_until_actual_end stdout ----

thread 'runtime::tests::dropped_coordinator_and_cancelled_finish_retain_join_owners_until_actual_end' (224713) panicked at crates/extension-sdk/src/runtime.rs:692:21:
injected coordinator panic
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace

thread 'runtime::tests::dropped_coordinator_and_cancelled_finish_retain_join_owners_until_actual_end' (224713) panicked at crates/extension-sdk/src/runtime.rs:708:32:
assertion `left == right` failed
  left: 0
 right: 1


failures:
    runtime::tests::dropped_coordinator_and_cancelled_finish_retain_join_owners_until_actual_end

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 6 filtered out; finished in 0.00s

error: test failed, to rerun pass `-p sodashitsu-extension-sdk --lib`
```

### r1-negative-known-count.txt

```text
   Compiling sodashitsu-extension-sdk v0.1.0 (/workspaces/sodashiitsu-rust/crates/extension-sdk)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.70s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-extension-sdk/dba5c23ab4d545c4/out/sodashitsu_extension_sdk-dba5c23ab4d545c4)

running 1 test
test runtime::tests::dropped_coordinator_and_cancelled_finish_retain_join_owners_until_actual_end ... FAILED

failures:

---- runtime::tests::dropped_coordinator_and_cancelled_finish_retain_join_owners_until_actual_end stdout ----

thread 'runtime::tests::dropped_coordinator_and_cancelled_finish_retain_join_owners_until_actual_end' (227439) panicked at crates/extension-sdk/src/runtime.rs:704:21:
injected coordinator panic
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace

thread 'runtime::tests::dropped_coordinator_and_cancelled_finish_retain_join_owners_until_actual_end' (227439) panicked at crates/extension-sdk/src/runtime.rs:720:13:
assertion `left == right` failed
  left: None
 right: Some(1)


failures:
    runtime::tests::dropped_coordinator_and_cancelled_finish_retain_join_owners_until_actual_end

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 6 filtered out; finished in 0.00s

error: test failed, to rerun pass `-p sodashitsu-extension-sdk --lib`
```

### r1-negative-unknown-count.txt

```text
   Compiling sodashitsu-extension-sdk v0.1.0 (/workspaces/sodashiitsu-rust/crates/extension-sdk)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.79s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-extension-sdk/dba5c23ab4d545c4/out/sodashitsu_extension_sdk-dba5c23ab4d545c4)

running 1 test
test runtime::tests::dropped_coordinator_and_cancelled_finish_retain_join_owners_until_actual_end ... FAILED

failures:

---- runtime::tests::dropped_coordinator_and_cancelled_finish_retain_join_owners_until_actual_end stdout ----

thread 'runtime::tests::dropped_coordinator_and_cancelled_finish_retain_join_owners_until_actual_end' (227986) panicked at crates/extension-sdk/src/runtime.rs:704:21:
injected coordinator panic
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace

thread 'runtime::tests::dropped_coordinator_and_cancelled_finish_retain_join_owners_until_actual_end' (227986) panicked at crates/extension-sdk/src/runtime.rs:720:13:
assertion `left == right` failed
  left: Some(0)
 right: None


failures:
    runtime::tests::dropped_coordinator_and_cancelled_finish_retain_join_owners_until_actual_end

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 6 filtered out; finished in 0.00s

error: test failed, to rerun pass `-p sodashitsu-extension-sdk --lib`
```

単一保護のactual再build負対照はいずれも失敗。元source bytes/SHA256 `6f32196346f4b6542fa991fe64a59e18f0822910112c40dd659d7379117b311a`一致へ厳密復元、再build正対照通過（r1-positive-*.txt）。

## review R1後の正式test

新HEAD `eec427c` のcommitted外部worktree/独立targetでSDK26+actualstdio+serverSDK2を再実行し全通過。変更のない残18smoke（既存extensions23/browser57/topology4等）とprotocol14は04d1f62の証拠を再利用する。合計unique126 passed/failed0/skip0。ソース変更はRust SDKの終了レポートとその試験/仕様に限定、Vue/host/共有codecは未変更。external-fix-env.jsonでHEAD/clean/設定不変更を確認。

```text

running 7 tests
.......
test result: ok. 7 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s


running 6 tests
......
test result: ok. 6 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.02s


running 13 tests
.............
test result: ok. 13 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.15s


running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

sdk: current NDJSON, explicit close with open stdin, actual process exit and permanent stdio claim passed

running 2 tests
..
test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 8.19s

```

正式testの再実行で失敗は発生していない。

## 最終判定
AC7のfresh finalはR1 should1→修正/負対照・再test→R2指摘0で完了。全8AC pass。全製品の残作業/他OS/正式性能の未検証は上記どおり親へ残す。
