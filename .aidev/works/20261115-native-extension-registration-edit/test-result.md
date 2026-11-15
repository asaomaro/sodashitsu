# 統合テスト結果: 現在の拡張登録編集API

## 実行したもの
- 子01-store: persist47 + extension-host70 + journal5 = 122件（子のscope）。詳細・負対照・実IOは01-store/test-result.md。
- 子02-api: core78 + server120 = 198件（current suite。子01と共通suiteは合計しない）。初回release smoke失敗、原因究明、修正・負対照と再検証は02-api/test-result.mdへ生出力を保持。
- 親: committed外部worktree 32722030f3c7a299f8190aa2f16172c8fbcd2101 の独立targetで全18入口smoke成功。既存Vue40 browser、extensions23、topology4と親の実EACCES1を合わせ68件の結合検証が成功（他の例smokeは件数へ加算しない）。driver/external-env.jsonと生出力external-smoke.txtを参照。
- 普通のOSユーザー uid1000 の実EACCESを作り、認証HTTP readでunreadable/configuration_unreadable、exists/version/document=null、mode000/元bytes維持、0600へ戻した後のready、正常停止を確認。unreadable-probe.py と unreadable-probe.txt。

## 受け入れ基準ごとの判定
- AC1: 結合確認済 — current user/project/missing読取、無publish/無mkdirは子01/02の実IO/Host試験。読取不能は親の実EACCES追加確認。
- AC2: 結合確認済 — 子02の認証HTTPと実Rust/Node、追加/同値更新/更新/削除/他Entry/順序/通常restart。
- AC3: 結合確認済 — 子01の実file version/CreateOnly/child競合/permission/symlinkと、子02の古いversion/不正・unsafe非修復HTTP、親EACCES非修復。
- AC4: 結合確認済 — 子02の2project実Rust peer、未承認/new digest待機・対象停止/他root run維持・失敗時再読込。file effectは一時run停止の保証ではない。
- AC5: 結合確認済 — 子01 current Document/Entry validationと、子02 native raw JSON/Unicode/nested duplicate/depth/nodes/合計64KiB・edit128KiB専用経路。
- AC6: 結合確認済 — 子02の実HTTP/WS同session grant、偽/foreign/closed画面、header-only早期拒否、canonical workspace UUID、不正target/root/body拒否。NDJSON管理権限なし。
- AC7: 結合確認済 — 子02実cooperative lock保留のHTTP応答未読/画面close/期限/foreign lock/stop/lease再利用、実TCP/handshake資源返却待ち、既存ticketとjournalのdomain/session/上限/期限/no replay。
- AC8: test成功 — 子の回帰・静的検証、親の全18/既存Vue40が成功。fresh final R1は別contextで指摘0件。

## 失敗の証跡
親のこのラウンドでは失敗が発生していない。子02の正式test R1で発生したShutdownIncompleteは、02-api/test-result.md/external-smoke-r1-before.txt/stop-diagnostic-r1.txtへ生出力を保持。実TCP/handshake資源が返るまで待つ修正8beff22後、子の再test R2と独立再点検は成功。親で失敗が出た場合は修正前にここへ追記する。

## 起動確認（smoke）
元configと復元configのSHA256は共に92347911751e323885a7b0bab2dc8e9c46150cd0847d51108dddf620907059e2。外部worktreeは同commitでclean。未追跡vendor targetを操作していない。

```text
$ python3 external-smoke-driver.py 32722030f3c7a299f8190aa2f16172c8fbcd2101
smoke: 20261115-native-extension-registration-edit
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
test result: ok. 10 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 4.24s


running 6 tests
......
test result: ok. 6 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 8.58s

$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && CARGO_TARGET_DIR=/tmp/soda-native-live-external-omw5fkrr/worktree/target ./scripts/smoke --web

Running 40 tests using 1 worker

(node:3986552) Warning: The 'NO_COLOR' env is ignored due to the 'FORCE_COLOR' env being set.
(Use `node --trace-warnings ...` to show where the warning was created)


[1/40] tests/browser.spec.ts:8:1 › login, cancel, shell, native Unicode/IME/clipboard, focus and narrow geometry
[2/40] tests/browser.spec.ts:34:1 › stop/cancel/new run/delete and normal restart keep UUIDs without adopting a process
[3/40] tests/browser.spec.ts:46:1 › network reconnect gets a new connection and never replays an old input batch
[4/40] tests/browser.spec.ts:55:1 › malformed current frames stop input until explicit reconnect; logout revokes the other tab
[5/40] tests/browser.spec.ts:64:1 › failed start and oversized paste are visible failures without an implicit fallback
[6/40] tests/browser.spec.ts:71:1 › actual VT history, attributes, alternate screen and enhanced input reach the same raw process
[7/40] tests/browser.spec.ts:110:1 › repeated subscription failures stop automatic reconnect after six attempts
[8/40] tests/browser.spec.ts:117:1 › keyboard alone reaches dialogs, pane selection, history and copy after process exit
[9/40] tests/browser.spec.ts:127:1 › a pending first commit keeps select-all disabled and never focuses an unpainted terminal
[10/40] tests/browser.spec.ts:136:1 › malformed native wide-cell layout closes without rendering or ACK
[11/40] tests/browser.spec.ts:145:1 › workspace tabs add, split, name, reorder and close real panes
[12/40] tests/browser.spec.ts:167:1 › a delayed created pane deleted by another client never leaves the browser on a missing selection
[13/40] tests/browser.spec.ts:180:1 › a delayed add result preserves a manually focused inactive tab after closing the pending dialog
[14/40] tests/browser.spec.ts:191:1 › keyboard alone manages tabs and panes in a narrow viewport without leaking UI keys
[15/40] tests/browser.spec.ts:205:1 › stale dialog targets and malformed topology replies stay visible without retargeting a pane
[16/40] tests/browser.spec.ts:218:1 › a failed late reply keeps a different tab focus and never resends an accepted add
[17/40] tests/browser.spec.ts:227:1 › closing a tab rechecks a changed confirmation set before sending any close
[18/40] tests/browser.spec.ts:238:1 › the server rejects an unseen changed close set before any pane exits and the UI asks again
[19/40] tests/browser.spec.ts:252:1 › a delayed native close event cannot clear a newly reopened confirmation
[20/40] tests/browser.spec.ts:260:1 › nested panes retain their own output, splitter preview cancels, and zoom restores running panes
[21/40] tests/browser.spec.ts:302:1 › real 9, 32 and 64 panes render individually and a slow tail retires before 63 paced unsubscriptions
[22/40] tests/browser.spec.ts:351:1 › a delayed pane status and first paint preserve a newer keyboard focus on an inactive tab
[23/40] tests/browser.spec.ts:364:1 › a hidden status HTTP read aborts before it can block another panes in-flight unsubscribe
[24/40] tests/browser.spec.ts:386:1 › pane mouse and paste ownership survives remote focus, remote zoom and narrow keyboard selection
[25/40] tests/browser.spec.ts:410:1 › a delayed zoom reply keeps a later keyboard focus on an inactive tab
[26/40] tests/browser.spec.ts:422:1 › closing the selected pane retains the surviving terminal widget and its input ownership
[27/40] tests/browser.spec.ts:434:1 › an accepted resize reports its original pane and run after switching tabs
[28/40] tests/extensions-browser.spec.ts:15:1 › actual Rust and Node peers expose full current registration, logs and explicit saved controls
[29/40] tests/extensions-browser.spec.ts:31:1 › project decisions confirm the actual root and complete JSON, and enabling does not approve it
[30/40] tests/extensions-browser.spec.ts:43:1 › modal traps keyboard, stops observations on close and stays within a 390px viewport
[31/40] tests/extensions-browser.spec.ts:59:1 › an accepted change survives close and reopen without replay or a late focus steal
[32/40] tests/extensions-browser.spec.ts:69:1 › closing an unsubmitted confirmation discards it while retaining no change request
[33/40] tests/extensions-browser.spec.ts:77:1 › returning from details restores the same registration button
[34/40] tests/extensions-browser.spec.ts:82:1 › periodic observation does not repeatedly fetch full registration JSON
[35/40] tests/extensions-browser.spec.ts:89:1 › a changed digest invalidates confirmation and removal falls back to the manager heading
[36/40] tests/extensions-browser.spec.ts:100:1 › a renewed real connection reads a known accepted result after a lost HTTP reply without replay
[37/40] tests/extensions-browser.spec.ts:115:1 › closing a pending registration read aborts it and ignores the late reply after reopen
[38/40] tests/extensions-browser.spec.ts:124:1 › session revocation clears private candidates and operation results from the UI
[39/40] tests/extensions-browser.spec.ts:133:1 › dismissing a completed result retains a keyboard focus inside the modal
[40/40] tests/extensions-browser.spec.ts:139:1 › keyboard alone selects, reads logs, cancels, confirms and returns without leaking PTY input
  40 passed (2.9m)
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && CARGO_TARGET_DIR=/tmp/soda-native-live-external-omw5fkrr/worktree/target ./scripts/smoke --topology

running 4 tests
....
test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 1.01s

smoke: pass (exit 0, 18 本)
18 external smokes passed; config restored exactly; worktree clean
```

```text
$ python3 unreadable-probe.py /tmp/soda-native-live-external-omw5fkrr/worktree/target/release/soda
{"uid": 1000, "actual_eacces": true, "status": "unreadable", "problem": "configuration_unreadable", "bytes_preserved": true, "mode_preserved_during_denial": true, "restored_ready": true, "shutdown": 0}
```

## 子からの結合申し送りの解消
01のscreen/Registry/Host/journal/HTTP/実peer/restart/stop結合は02の認証HTTP・実WS/実process/実保留IOが検証。既存Vueと全18入口は親が検証する。02で未強制だったunreadable診断は親のuid1000実EACCESで検証。

## 未検証の穴（skip / 環境不足）
- GNU Linux実OSのみ。他OS/backend、正式PSS/CPU/latency、実LANはnative親T11へ残す。本leafで受入済みとしない。
- Vue登録editor/current package/SDK/業務serviceは次leaf以降。本leafのAPI受入で親T7全体を完了にしない。
- 同OSの非協調writerによる既存file renameの完全CAS、OS sandbox、fsync durabilityは保証しない。新規空.sodaが後のfile保存失敗後に残る場合がある。file effect noneを「一切directory変更なし」と扱わない。
- 実OSの停止不能なsyscallを人工的に再現したとは主張しない。保留IOは実cooperative lock、commit ownershipは01のpool/Context/lease試験と02の同じWriteTicket/Files共有pool接続・shutdown資源所有で確認した。
