# テスト結果: 現在の拡張登録editor

## 正式test R1の判定
- 現在のfrontend全120件、外部browser全57件（新規17/既存40）、外部extensions23/topology4の合計204個の番号付きsuite caseが成功。例smokeの内部assertや途中の再実行を加算しない。
- frontend unit対象の型/clientはT3以降不変更。最新Vue/vue-tsc/Vite+native埋込buildと正式committed全57browser/全18smoke成功。whole Rust suiteはfrontend-only変更で理由なく二重実行していない。
- 正式test R1では失敗なし。coding中のcompiler/fixture/focus/サイズ失敗と意図的負対照は以下の生出力へ保持し、後の成功で置き換えない。

## 受け入れ基準ごとの判定
- AC1: pass — user/project/missing/diagnostic、read無mkdir/保存先切替、実64KiB current read。
- AC2: pass — 実Rust/Node UI CRUD/順序/全fields/Unicode/views、通常restart。single最大Entryも編集可能。
- AC3: pass — 固定した確認と取消、immutable ID/current検証、raw duplicateの実HTTP拒否/bytes非変更、単体のoverflow/escape保持。
- AC4: pass — 手動変更の競合、source無効化・コピー可能draft・新versionへの非bind、project未承認/承認後変更で再pending、既存管理回帰。
- AC5: pass — knownID/no replay、close/reopen/応答喪失、実時間累計30/手動単発/404、no-op bytes/inode/mode、各settled effect/cleanupのcontract。
- AC6: pass — strict namespace/source/record/intent/上限、実connection/epoch、取消/遅いsource非適用、session失効private消去。
- AC7: pass — keyboard/390px/PTY入力非漏洩、focus全経路と非奪取・queuedclose既存回帰。editor-narrow.pngも保存。
- AC8: test pass — frontend120/実browser57/全18/文書成功。fresh final R1は独立contextで指摘0件。
- AC-I1: pass — native dialog stages/明示close、未送信確認破棄/accepted保持。
- AC-I2: pass — 全raw/root/path/version確認と取消無送信、結果不明非replay。
- AC-I3: pass — native button Enter/Spaceとtextarea Enter改行、Tab/Shift+Tab/Escape。
- AC-I4: pass — 入口/取消/戻る、結果了承/草稿破棄/手動照会/切断focus、遅いreply非奪取。
- AC-I5: pass — App全management blocking、実browser frame前提assert後のPTY無入力、390px幾何/スクロール、既存40回帰。

## 現在の未検証の穴（skip / 環境不足）
- suitesの最終runはskip0。GNU Linuxの隔離server/実Rust・Node peer/Chromiumで確認。Windows/macOS/実LAN/正式PSS・CPU・latencyの受入はnative親T11へ残し、合格扱いしない。
- package/SDK/業務services、残workspace/agent/desktop/media、残UIはnative親T7以降で未完了。このleafを全製品完了と扱わない。
- finite journalの32件/確定後5分/restart時消失、OS sandboxではないこと等は既存backendの明示保証範囲。frontendは404を未実行の証明にしない。

## 実行したもの
- T1: pnpm --dir web build（vue-tsc/Vite）成功、frontend全119件成功（skip0）。t1-build.txt / t1-tests.txt。
- raw body保持の保護1点だけをJSON.parse/stringifyへ戻し、実build→指定試験失敗→source bytes/SHA厳密復元→実build→全119成功。t1-negative-env.json、negative-raw-body.py。負対照の5 skippedは意図的なtest-name選択で、正対照全119はskip0。

## 失敗の証跡
T1初回typecheckでnever関数のconst宣言によるTypeScript narrowingエラー。function宣言にして成功。生出力:

```text
$ pnpm --dir web typecheck
$ vue-tsc --noEmit
src/registrations.ts(46,17): error TS18046: 'doc.extensions' is of type 'unknown'.
src/registrations.ts(47,26): error TS7006: Parameter 'e' implicitly has an 'any' type.
src/registrations.ts(47,98): error TS7006: Parameter 'e' implicitly has an 'any' type.
[ELIFECYCLE] Command failed with exit code 2.
```

保護1点だけの意図的な負対照:

```text
$ pnpm --dir web exec vitest run tests/registrations.test.ts -t 'preserves exact duplicate keys'

 RUN  v5.0.1 /workspaces/sodashiitsu-rust/web

 ❯ tests/registrations.test.ts (6 tests | 1 failed | 5 skipped) 9ms
   ❯ current registration wire and raw entry ownership (6)
     × preserves exact duplicate keys, numeric overflow and escapes for native server rejection 8ms

⎯⎯⎯⎯⎯⎯⎯ Failed Tests 1 ⎯⎯⎯⎯⎯⎯⎯

 FAIL  tests/registrations.test.ts > current registration wire and raw entry ownership > preserves exact duplicate keys, numeric overflow and escapes for native server rejection
AssertionError: expected '{"operation_id":"11111111-1111-4111-8…' to contain '"entry": { "id":"sample", "enabled":f…'

- Expected
+ Received

- "entry": { "id":"sample", "enabled":false, "enabled":true }
- }}
+ {"operation_id":"11111111-1111-4111-8111-111111111111","target":{"scope":"user"},"version":"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa","edit":{"kind":"replace","id":"sample","entry":{"id":"sample","enabled":true}}}

 ❯ tests/registrations.test.ts:40:20


⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯[1/1]⎯


 Test Files  1 failed (1)
      Tests  1 failed | 5 skipped (6)
   Start at  08:24:17
   Duration  207ms (transform 75%, import 14%, tests 8%, worker 2%)

```

## 起動確認（smoke）
正式test R1: committed外部worktree `2da0234e6656f0c9756d366a41bcbfb56b75d558` の独立targetで全18入口成功。Vue build後の埋込asset bytes一致とclean worktreeを確認。元/復元configのSHA256は共に `b5e7f021b4c70087d3e737874b4979becd4f59af019ba0bfbc3c0453cb2ef6bd`。新規17+既存40browser、実Rust/Node/API/PTY、TLS/通常restartを含む。

```text
$ python3 external-smoke-driver.py 2da0234e6656f0c9756d366a41bcbfb56b75d558
smoke: 20261115-native-extension-editor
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
test result: ok. 7 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 4.11s


running 10 tests
..........
test result: ok. 10 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 4.23s


running 6 tests
......
test result: ok. 6 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 8.60s

$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && CARGO_TARGET_DIR=/tmp/soda-native-live-external-omw5fkrr/worktree/target ./scripts/smoke --web

Running 57 tests using 1 worker

(node:4139691) Warning: The 'NO_COLOR' env is ignored due to the 'FORCE_COLOR' env being set.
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
test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 1.01s

smoke: pass (exit 0, 18 本)
18 external smokes passed; config restored exactly; worktree clean
```

## T1時点で後続へ残した検証（解消済み）
T2 editor/実browser/入力・focus/結果観測とT3境界/文書は後続で実施。正式testで新規17+既存40browser/全18smoke成功。fresh final R1で全体を独立点検し指摘0件。

## T2 browser R1: restart fixtureのログイン前提の誤り
実Rust/Node CRUD等の後、通常restartで有効なCookieを維持して自動ログイン済みになるのに、fixtureのlogin helperで再度token欄を待ってtimeout。製品はログイン済みで、他5件は成功。修正前の生出力:

```text
$ SODA_TEST_EXTENSION_BIN=target/release/soda-extension-fixture SODA_SERVER_BIN=target/release/soda pnpm --dir web exec playwright test registrations-browser.spec.ts

Running 6 tests using 1 worker

(node:4081031) Warning: The 'NO_COLOR' env is ignored due to the 'FORCE_COLOR' env being set.
(Use `node --trace-warnings ...` to show where the warning was created)


[1/6] tests/registrations-browser.spec.ts:18:1 › actual Rust and Node registrations save through the UI, preserve complete fields and order, remove and restart
  1) tests/registrations-browser.spec.ts:18:1 › actual Rust and Node registrations save through the UI, preserve complete fields and order, remove and restart 

    Test timeout of 60000ms exceeded.

    Error: locator.fill: Test timeout of 60000ms exceeded.
    Call log:
      - waiting for getByLabel('ログイントークン')


       at harness.ts:24

      22 |  try{await soda.start();await use(soda);}finally{await soda.stop();await rm(directory,{recursive:true,force:true});}
      23 | }});
    > 24 | export async function login(page:Page,soda:Harness){await page.goto(soda.url);await page.getByLabel('ログイントークン').fill(soda.token);await page.getByRole('button',{name:'ログイン',exact:true}).click();await expect(page.getByRole('status')).toHaveText('接続済み');}
         |                                                                                                                 ^
      25 | export async function create(page:Page,soda:Harness,shell='/bin/sh'){
      26 |  await page.getByRole('button',{name:'ワークスペースを作成',exact:true}).click();await expect(page.getByRole('dialog')).toBeVisible();
      27 |  await page.getByLabel('作業フォルダ（絶対パス）').fill(soda.project);await page.getByLabel('起動するプログラム').fill(shell);await page.getByRole('button',{name:'作成して起動'}).click();
        at login (/workspaces/sodashiitsu-rust/web/tests/harness.ts:24:113)
        at /workspaces/sodashiitsu-rust/web/tests/registrations-browser.spec.ts:31:75

    attachment #1: screenshot (image/png) ──────────────────────────────────────────────────────────
    test-results/registrations-browser-actu-4e8e6-nd-order-remove-and-restart/test-failed-1.png
    ────────────────────────────────────────────────────────────────────────────────────────────────

    Error Context: test-results/registrations-browser-actu-4e8e6-nd-order-remove-and-restart/error-context.md


(node:4083006) Warning: The 'NO_COLOR' env is ignored due to the 'FORCE_COLOR' env being set.
(Use `node --trace-warnings ...` to show where the warning was created)


[2/6] tests/registrations-browser.spec.ts:36:1 › project registration shows the resolved destination and still needs separate approval
[3/6] tests/registrations-browser.spec.ts:48:1 › manual source changes conflict without overwrite or replay and retain the submitted input for copying
[4/6] tests/registrations-browser.spec.ts:57:1 › duplicate keys reach native validation unchanged and a malformed source is never repaired by the UI
[5/6] tests/registrations-browser.spec.ts:65:1 › an accepted edit survives close, reopen and lost reply with only known-ID reads and no late focus steal
[6/6] tests/registrations-browser.spec.ts:72:1 › keyboard cancellation, narrow layout and text input stay inside the editor without PTY keys
  1 failed
    tests/registrations-browser.spec.ts:18:1 › actual Rust and Node registrations save through the UI, preserve complete fields and order, remove and restart 
  5 passed (1.2m)
```

## T2 focus回帰: 結果了承でfocusがdialog外へ落ちる
実browser追加検証で、結果了承のbuttonを取り除いた後、activeElementがdialog内にないことを確認。修正前の生出力:

```text
$ SODA_TEST_EXTENSION_BIN=target/release/soda-extension-fixture SODA_SERVER_BIN=target/release/soda pnpm --dir web exec playwright test registrations-browser.spec.ts --grep 'acknowledging a result'

Running 1 test using 1 worker

(node:4091424) Warning: The 'NO_COLOR' env is ignored due to the 'FORCE_COLOR' env being set.
(Use `node --trace-warnings ...` to show where the warning was created)


[1/1] tests/registrations-browser.spec.ts:121:1 › acknowledging a result or discarding a draft leaves keyboard focus inside the editor
  1) tests/registrations-browser.spec.ts:121:1 › acknowledging a result or discarding a draft leaves keyboard focus inside the editor 

    Error: expect(received).toBe(expected) // Object.is equality

    Expected: true
    Received: false

      121 | test('acknowledging a result or discarding a draft leaves keyboard focus inside the editor',async({page,soda})=>{
      122 |  await login(page,soda);await open(page);await fill(page,native('focus',false));await confirm(page);await succeeded(page);
    > 123 |  await acknowledge(page);expect(await editor(page).evaluate(d=>d.contains(document.activeElement))).toBe(true);
          |                                                                                                     ^
      124 |  await editor(page).getByRole('button',{name:'編集 focus',exact:true}).click();await editor(page).getByRole('button',{name:'入力を破棄して読み直す',exact:true}).click();await expect(editor(page).getByRole('button',{name:'Rustの登録を追加',exact:true})).toBeEnabled();expect(await editor(page).evaluate(d=>d.contains(document.activeElement))).toBe(true);
      125 | });
      126 |
        at /workspaces/sodashiitsu-rust/web/tests/registrations-browser.spec.ts:123:101

    attachment #1: screenshot (image/png) ──────────────────────────────────────────────────────────
    test-results/registrations-browser-ackn-a132b-ard-focus-inside-the-editor/test-failed-1.png
    ────────────────────────────────────────────────────────────────────────────────────────────────

    Error Context: test-results/registrations-browser-ackn-a132b-ard-focus-inside-the-editor/error-context.md


  1 failed
    tests/registrations-browser.spec.ts:121:1 › acknowledging a result or discarding a draft leaves keyboard focus inside the editor 
```

## T2 focus正対照 R1: 手動照会button無効化の遅いblur
readSourceの削除後focus救済は成功したが、遅い手動照会でdisabledにしたbuttonのblurがnextTickより後に起き、dialog外へ落ちる新試験が失敗した。source bytes/SHAは既に厳密復元済み、正対照の失敗は成功扱いしない。生出力:

```text
$ SODA_TEST_EXTENSION_BIN=target/release/soda-extension-fixture SODA_SERVER_BIN=target/release/soda pnpm --dir web exec playwright test registrations-browser.spec.ts --grep 'acknowledging a result|manual result read|loss during confirmation|connection renewal|lost reply'

Running 5 tests using 1 worker

(node:4097515) Warning: The 'NO_COLOR' env is ignored due to the 'FORCE_COLOR' env being set.
(Use `node --trace-warnings ...` to show where the warning was created)


[1/5] tests/registrations-browser.spec.ts:65:1 › an accepted edit survives close, reopen and lost reply with only known-ID reads and no late focus steal
[2/5] tests/registrations-browser.spec.ts:82:1 › connection renewal keeps a copyable draft but invalidates its old source and never rebinds a new version
[3/5] tests/registrations-browser.spec.ts:121:1 › acknowledging a result or discarding a draft leaves keyboard focus inside the editor
[4/5] tests/registrations-browser.spec.ts:127:1 › a manual result read keeps focus inside while its button is disabled and the reply is delayed
  1) tests/registrations-browser.spec.ts:127:1 › a manual result read keeps focus inside while its button is disabled and the reply is delayed 

    Error: expect(received).toBe(expected) // Object.is equality

    Expected: true
    Received: false

      129 |  await page.route('**/api/v1/extension-registrations/edit',async route=>{const response=await route.fetch(),value=await response.json();await route.fulfill({json:{...value,status:'queued',write_id:null,changed:null,error:null,effect:'none',cleanup_incomplete:false}});});
      130 |  await page.route('**/api/v1/extension-registrations/operation',async route=>{reads++;if(reads===1){await route.fulfill({status:404,contentType:'application/json',body:'{}'});return;}const response=await route.fetch();held=true;await new Promise<void>(resolve=>{release=resolve;});await route.fulfill({response});});
    > 131 |  await confirm(page);await expect(result(page)).toContainText('未実行の証明ではありません');await editor(page).getByRole('button',{name:'結果を再確認',exact:true}).click();await expect.poll(()=>held).toBe(true);expect(await editor(page).evaluate(d=>d.contains(document.activeElement))).toBe(true);release();await succeeded(page);expect(reads).toBe(2);
          |                                                                                                                                                                                                                                                                            ^
      132 | });
      133 |
      134 | test('connection loss during confirmation returns to a disabled copyable draft with focus still inside',async({page,soda})=>{
        at /workspaces/sodashiitsu-rust/web/tests/registrations-browser.spec.ts:131:268

    attachment #1: screenshot (image/png) ──────────────────────────────────────────────────────────
    test-results/registrations-browser-a-ma-e34f9-ed-and-the-reply-is-delayed/test-failed-1.png
    ────────────────────────────────────────────────────────────────────────────────────────────────

    Error Context: test-results/registrations-browser-a-ma-e34f9-ed-and-the-reply-is-delayed/error-context.md


(node:4097793) Warning: The 'NO_COLOR' env is ignored due to the 'FORCE_COLOR' env being set.
(Use `node --trace-warnings ...` to show where the warning was created)


[5/5] tests/registrations-browser.spec.ts:134:1 › connection loss during confirmation returns to a disabled copyable draft with focus still inside
  1 failed
    tests/registrations-browser.spec.ts:127:1 › a manual result read keeps focus inside while its button is disabled and the reply is delayed 
  4 passed (6.1s)
```

## T2 修正後の検証
- 新規13種類の各scenarioの成功をscoped runで確認（R1の不変4、fixture訂正R2の2、追加4、focus修正後5の重複を加算しない）。最新codeの全13単一runは正式testへ残す。
- 最新web/vue-tsc/Viteとnative埋込serverの実build成功、frontend全119成功。rawはt2-build.txt/t2-server-build.txt/t2-tests.txt。
- focus修正後は応答喪失非奪取・再接続草稿・結果了承/草稿破棄・手動照会・確認中切断の5件を再検証し成功。t2-focus-positive.txt。
- readSource救済と手動aria-disabledを一つずつ戻す2つの負対照は、各web/native実build後に指定assertが失敗。各source bytes/SHA厳密復元、最終再build/正対照5成功。t2-negative-focus-env.json。
- 初回focus負対照後の正対照R1のmanual失敗は上記とt2-focus-positive-r1.txt/t2-negative-focus-env-r1.jsonに保持し、後の成功へ置き換えない。

意図的な保護1点の負対照（それぞれ別build）:

```text
$ pnpm --dir web exec playwright test registrations-browser.spec.ts --grep 'acknowledging a result'

Running 1 test using 1 worker

(node:4102731) Warning: The 'NO_COLOR' env is ignored due to the 'FORCE_COLOR' env being set.
(Use `node --trace-warnings ...` to show where the warning was created)


[1/1] tests/registrations-browser.spec.ts:121:1 › acknowledging a result or discarding a draft leaves keyboard focus inside the editor
  1) tests/registrations-browser.spec.ts:121:1 › acknowledging a result or discarding a draft leaves keyboard focus inside the editor 

    Error: expect(received).toBe(expected) // Object.is equality

    Expected: true
    Received: false

      121 | test('acknowledging a result or discarding a draft leaves keyboard focus inside the editor',async({page,soda})=>{
      122 |  await login(page,soda);await open(page);await fill(page,native('focus',false));await confirm(page);await succeeded(page);
    > 123 |  await acknowledge(page);expect(await editor(page).evaluate(d=>d.contains(document.activeElement))).toBe(true);
          |                                                                                                     ^
      124 |  await editor(page).getByRole('button',{name:'編集 focus',exact:true}).click();await editor(page).getByRole('button',{name:'入力を破棄して読み直す',exact:true}).click();await expect(editor(page).getByRole('button',{name:'Rustの登録を追加',exact:true})).toBeEnabled();expect(await editor(page).evaluate(d=>d.contains(document.activeElement))).toBe(true);
      125 | });
      126 |
        at /workspaces/sodashiitsu-rust/web/tests/registrations-browser.spec.ts:123:101

    attachment #1: screenshot (image/png) ──────────────────────────────────────────────────────────
    test-results/registrations-browser-ackn-a132b-ard-focus-inside-the-editor/test-failed-1.png
    ────────────────────────────────────────────────────────────────────────────────────────────────

    Error Context: test-results/registrations-browser-ackn-a132b-ard-focus-inside-the-editor/error-context.md


  1 failed
    tests/registrations-browser.spec.ts:121:1 › acknowledging a result or discarding a draft leaves keyboard focus inside the editor 
```

```text
$ pnpm --dir web exec playwright test registrations-browser.spec.ts --grep 'manual result read'

Running 1 test using 1 worker

(node:4104144) Warning: The 'NO_COLOR' env is ignored due to the 'FORCE_COLOR' env being set.
(Use `node --trace-warnings ...` to show where the warning was created)


[1/1] tests/registrations-browser.spec.ts:127:1 › a manual result read keeps focus inside while its button is disabled and the reply is delayed
  1) tests/registrations-browser.spec.ts:127:1 › a manual result read keeps focus inside while its button is disabled and the reply is delayed 

    Error: expect(received).toBe(expected) // Object.is equality

    Expected: true
    Received: false

      129 |  await page.route('**/api/v1/extension-registrations/edit',async route=>{const response=await route.fetch(),value=await response.json();await route.fulfill({json:{...value,status:'queued',write_id:null,changed:null,error:null,effect:'none',cleanup_incomplete:false}});});
      130 |  await page.route('**/api/v1/extension-registrations/operation',async route=>{reads++;if(reads===1){await route.fulfill({status:404,contentType:'application/json',body:'{}'});return;}const response=await route.fetch();held=true;await new Promise<void>(resolve=>{release=resolve;});await route.fulfill({response});});
    > 131 |  await confirm(page);await expect(result(page)).toContainText('未実行の証明ではありません');await editor(page).getByRole('button',{name:'結果を再確認',exact:true}).click();await expect.poll(()=>held).toBe(true);expect(await editor(page).evaluate(d=>d.contains(document.activeElement))).toBe(true);release();await succeeded(page);expect(reads).toBe(2);
          |                                                                                                                                                                                                                                                                            ^
      132 | });
      133 |
      134 | test('connection loss during confirmation returns to a disabled copyable draft with focus still inside',async({page,soda})=>{
        at /workspaces/sodashiitsu-rust/web/tests/registrations-browser.spec.ts:131:268

    attachment #1: screenshot (image/png) ──────────────────────────────────────────────────────────
    test-results/registrations-browser-a-ma-e34f9-ed-and-the-reply-is-delayed/test-failed-1.png
    ────────────────────────────────────────────────────────────────────────────────────────────────

    Error Context: test-results/registrations-browser-a-ma-e34f9-ed-and-the-reply-is-delayed/error-context.md


  1 failed
    tests/registrations-browser.spec.ts:127:1 › a manual result read keeps focus inside while its button is disabled and the reply is delayed 
```

正対照:

```text
$ pnpm --dir web exec playwright test registrations-browser.spec.ts --grep 'acknowledging a result|manual result read|loss during confirmation|connection renewal|lost reply'

Running 5 tests using 1 worker

(node:4105611) Warning: The 'NO_COLOR' env is ignored due to the 'FORCE_COLOR' env being set.
(Use `node --trace-warnings ...` to show where the warning was created)


[1/5] tests/registrations-browser.spec.ts:65:1 › an accepted edit survives close, reopen and lost reply with only known-ID reads and no late focus steal
[2/5] tests/registrations-browser.spec.ts:82:1 › connection renewal keeps a copyable draft but invalidates its old source and never rebinds a new version
[3/5] tests/registrations-browser.spec.ts:121:1 › acknowledging a result or discarding a draft leaves keyboard focus inside the editor
[4/5] tests/registrations-browser.spec.ts:127:1 › a manual result read keeps focus inside while its button is disabled and the reply is delayed
[5/5] tests/registrations-browser.spec.ts:134:1 › connection loss during confirmation returns to a disabled copyable draft with focus still inside
  5 passed (5.5s)
```

## T3の追加検証
- 保存先切替の未送信確認破棄/無mkdir、同値保存のbytes/inode/mode維持、実64KiB current文書の>64KiB responseをUIで読む3件成功。t3-browser.txt。
- frontend全120件成功（settled取消/期限のeffect/cleanupを保持するcontract試験1件追加）。t3-tests.txt。
- 最新Vue/static buildとnative埋込server build成功。t3-build.txt/t3-server-build.txt。正式testの全56browser/全18smoke、fresh finalはこれから実施する。

## cross R1の追加境界: 単一Entryのpretty膨張
backslashを多く含む有効な単一Entry、文書全体65536bytesの実fileを入力に、readは成功するが編集文字列が65591bytesとなって上限を超える失敗を確認。修正前の生出力:

```text
$ SODA_TEST_EXTENSION_BIN=target/release/soda-extension-fixture SODA_SERVER_BIN=target/release/soda pnpm --dir web exec playwright test registrations-browser.spec.ts --grep 'one full document-sized'

Running 1 test using 1 worker

(node:4120254) Warning: The 'NO_COLOR' env is ignored due to the 'FORCE_COLOR' env being set.
(Use `node --trace-warnings ...` to show where the warning was created)


[1/1] tests/registrations-browser.spec.ts:160:1 › one full document-sized entry remains editable when pretty printing would exceed the raw input limit
  1) tests/registrations-browser.spec.ts:160:1 › one full document-sized entry remains editable when pretty printing would exceed the raw input limit 

    Error: expect(received).toBeLessThanOrEqual(expected)

    Expected: <= 65536
    Received:    65591

      161 |  const entry={id:'large',execution:{kind:'native',program:'/tmp/not-executed',args:Array(4).fill('\\'.repeat(8192))},description:null,enabled:false,allow:[],main_view:null,views:[],on_unresponsive:'pass',cwd:null};
      162 |  const doc={schema_version:1,extensions:[entry]},excess=Buffer.byteLength(JSON.stringify(doc))-65536;expect(excess).toBeGreaterThan(0);entry.execution.args[3]='\\'.repeat(8192-Math.ceil(excess/2));if(Buffer.byteLength(JSON.stringify(doc))<65536)entry.execution.args[3]+='x';expect(Buffer.byteLength(JSON.stringify(doc))).toBe(65536);expect(Buffer.byteLength(JSON.stringify(entry,null,2))).toBeGreaterThan(65536);
    > 163 |  await configure(soda,[entry]);await login(page,soda);await open(page);await editor(page).getByRole('button',{name:'編集 large',exact:true}).click();const raw=await editor(page).getByLabel('登録内容（JSON・全項目）').inputValue();expect(Buffer.byteLength(raw)).toBeLessThanOrEqual(65536);expect(JSON.parse(raw)).toEqual(entry);
          |                                                                                                                                                                                                                                                          ^
      164 |  await confirm(page);await succeeded(page);await expect(result(page)).toContainText('なし（同じ内容）');expect((await saved(soda)).extensions).toEqual([entry]);
      165 | });
      166 |
        at /workspaces/sodashiitsu-rust/web/tests/registrations-browser.spec.ts:163:250

    attachment #1: screenshot (image/png) ──────────────────────────────────────────────────────────
    test-results/registrations-browser-one--4b428--exceed-the-raw-input-limit/test-failed-1.png
    ────────────────────────────────────────────────────────────────────────────────────────────────

    Error Context: test-results/registrations-browser-one--4b428--exceed-the-raw-input-limit/error-context.md


  1 failed
    tests/registrations-browser.spec.ts:160:1 › one full document-sized entry remains editable when pretty printing would exceed the raw input limit 
```

## cross修正の負対照 / 正対照
current sourceから作る編集/削除控えを共通editableJSONへ接続し、prettyが64KiBを超える場合だけcompact化。user入力のraw保存は変更しない。保護1点だけを戻すactual web/native build負対照で65591bytesの同じassert失敗、source bytes/SHA厳密復元・再build・正対照成功。t3-size-negative-env.json。

```text
$ pnpm --dir web exec playwright test registrations-browser.spec.ts --grep 'one full document-sized'

Running 1 test using 1 worker

(node:4123083) Warning: The 'NO_COLOR' env is ignored due to the 'FORCE_COLOR' env being set.
(Use `node --trace-warnings ...` to show where the warning was created)


[1/1] tests/registrations-browser.spec.ts:160:1 › one full document-sized entry remains editable when pretty printing would exceed the raw input limit
  1) tests/registrations-browser.spec.ts:160:1 › one full document-sized entry remains editable when pretty printing would exceed the raw input limit 

    Error: expect(received).toBeLessThanOrEqual(expected)

    Expected: <= 65536
    Received:    65591

      161 |  const entry={id:'large',execution:{kind:'native',program:'/tmp/not-executed',args:Array(4).fill('\\'.repeat(8192))},description:null,enabled:false,allow:[],main_view:null,views:[],on_unresponsive:'pass',cwd:null};
      162 |  const doc={schema_version:1,extensions:[entry]},excess=Buffer.byteLength(JSON.stringify(doc))-65536;expect(excess).toBeGreaterThan(0);entry.execution.args[3]='\\'.repeat(8192-Math.ceil(excess/2));if(Buffer.byteLength(JSON.stringify(doc))<65536)entry.execution.args[3]+='x';expect(Buffer.byteLength(JSON.stringify(doc))).toBe(65536);expect(Buffer.byteLength(JSON.stringify(entry,null,2))).toBeGreaterThan(65536);
    > 163 |  await configure(soda,[entry]);await login(page,soda);await open(page);await editor(page).getByRole('button',{name:'編集 large',exact:true}).click();const raw=await editor(page).getByLabel('登録内容（JSON・全項目）').inputValue();expect(Buffer.byteLength(raw)).toBeLessThanOrEqual(65536);expect(JSON.parse(raw)).toEqual(entry);
          |                                                                                                                                                                                                                                                          ^
      164 |  await confirm(page);await succeeded(page);await expect(result(page)).toContainText('なし（同じ内容）');expect((await saved(soda)).extensions).toEqual([entry]);
      165 | });
      166 |
        at /workspaces/sodashiitsu-rust/web/tests/registrations-browser.spec.ts:163:250

    attachment #1: screenshot (image/png) ──────────────────────────────────────────────────────────
    test-results/registrations-browser-one--4b428--exceed-the-raw-input-limit/test-failed-1.png
    ────────────────────────────────────────────────────────────────────────────────────────────────

    Error Context: test-results/registrations-browser-one--4b428--exceed-the-raw-input-limit/error-context.md


  1 failed
    tests/registrations-browser.spec.ts:160:1 › one full document-sized entry remains editable when pretty printing would exceed the raw input limit 
```

修正後の最大単一Entry試験も成功。削除控え/取消の追加assert後、同じ対象caseだけ再実行する。

T3の単一Entryサイズ修正はT3重要taskcheck R1指摘0、cross R2指摘0。編集と削除控え/取消を実DOM/HTTPで確認し、17番目の新規browser caseが成功。最新codeの57browser全数・全18smokeは正式testへ。
