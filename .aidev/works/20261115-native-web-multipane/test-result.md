# テスト結果: 複数ペインの表示と入力

## 実行したもの
- server: `cargo test -p sodashitsu-server` — final-server-fixed.txtの62件成功、失敗0、skip0。最初の通し試験のprogram準備競合をD10で解消した。
- frontend: `pnpm --dir web test` — positive-resize-result-unit.txtの93件成功、失敗0、skip0。
- browser: current b400c18のcommitted外部worktreeで全27件成功、失敗0、skip0（external-smoke.txt）。local/前ラウンド/負対照の再実行を重複加算しない。
- 重複を除く最終対象は182 unique（server62 + frontend93 + browser27）。targeted再実行・負対照・外部smokeで同じcaseを加算しない。
- `pnpm --dir web build`、Rust release soda build、全workspace/all-targets/all-features clippy `-D warnings`、`cargo fmt -- --check`成功。実行logはfinal-build/release/clippy-fixed/fmt-fixed.txt。
- product task commits: f20c43d / 61d7542 / 24998fd / b76cc7a、test R1修正3b82f90、review R1修正b400c18。旧Node版との一致/移行検証は含まない。

## 受け入れ基準ごとの判定
- AC1: pass — nested実browserのright/down/寸法と各pane固有marker。leaf UUIDの同じDOM nodeがzoom/close後も生存する。
- AC2: pass — 実9/32/64paneの全marker/DOM/初回commitと64購読・65番目capacity。接続全体1in-flight/巡回unit、64control順次取得、128frame queueと共有payload budgetのgateをunit検証。budget量の算出/clearも別unitで確認し、実heap測定とは区別する。
- AC3: pass — activeだけinput、別paneへのfirst mouse/paste、native run/CID fence、未送信/再接続の破棄、IME/clipboard/history/VT/modesを実browser/unitで確認。
- AC4: pass — 実pointer/keyboard比率preview取消・保存・zoom/復帰。server topologyの保存ファイル一致と通常restartも成功。分割線を跨ぐfocus/dragも回帰試験と負対照で確認。
- AC5: pass — 実64表示後、63paneと別tabを構成し、末尾commitを保留したままlocal tabを切替。先頭unsubscribeがtransaction ownerとなり、63件のpaced解除後もwelcomeは増えず旧PTY/runが生存。status HTTP pendingもabortして解除を塞がない。
- AC6: pass — malformed/frame queue/slow paint/model budget/auth/run fences、close確認集合の既存raceを維持。観測上限は具体的な最終通知として残す。
- AC7: local tests/task commits/cross R2/committed外部17smokeは完了。fresh final R2指摘0を確認した。親T6全体は未完了。
- AC-I1: pass — 領域/見出し/selectorで入力先が変わり背景出力とremote focus-onlyでは変わらない。
- AC-I2: pass — mouse/keyboardで比率確定/取消、zoom対象と復帰を確認。
- AC-I3: pass — manual tab/selector/header/separator/zoomと端末CtrlShiftM。UI操作のbytesがPTYへ出ない。
- AC-I4: pass — status/paint待ちの後のfocusを奪わない。zoom後button復帰と遅いzoom replyの別focus維持を両立。remote zoomでhiddenになった旧入力は新paneへ流さない。
- AC-I5: pass — 390px/desktop、180x120最小とscroll、mobileの実screenがhostに収まった後の画像をroot目視。64paneは2560x1800の全領域をDOM寸法/画像で確認。

## 起動確認（smoke）
committed外部b400c18f6aa1b6df6f9b63089bea8477d4513d5b、専用targetで17項目成功。current全browser27を含む。root/外部targetは別path、external tracked/untracked clean、HEAD不変、config SHA eb7779f56045934ab2cd15f50a130dab104cb99abc90d500e339069c74d60851へexact復元をexternal-env.jsonで確認。新CLI入口はなく、既存--webの実27caseに新しい表示/操作入口の起動検証を含める。前ラウンドの失敗/成功もr1-before/r2-beforeに保持する。

```text
$ python3 /tmp/soda-multipane-external-smoke.py
smoke: 20261115-native-web-multipane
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
config smoke: user/project/root/digest/approve/deny/revoke/disabled/reload/future preservation passed; no extension executed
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
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && CARGO_TARGET_DIR=/tmp/soda-native-live-external-omw5fkrr/worktree/target ./scripts/smoke --web

Running 27 tests using 1 worker

(node:2952817) Warning: The 'NO_COLOR' env is ignored due to the 'FORCE_COLOR' env being set.
(Use `node --trace-warnings ...` to show where the warning was created)


[1/27] tests/browser.spec.ts:40:1 › login, cancel, shell, native Unicode/IME/clipboard, focus and narrow geometry
[2/27] tests/browser.spec.ts:66:1 › stop/cancel/new run/delete and normal restart keep UUIDs without adopting a process
[3/27] tests/browser.spec.ts:78:1 › network reconnect gets a new connection and never replays an old input batch
[4/27] tests/browser.spec.ts:87:1 › malformed current frames stop input until explicit reconnect; logout revokes the other tab
[5/27] tests/browser.spec.ts:96:1 › failed start and oversized paste are visible failures without an implicit fallback
[6/27] tests/browser.spec.ts:103:1 › actual VT history, attributes, alternate screen and enhanced input reach the same raw process
[7/27] tests/browser.spec.ts:142:1 › repeated subscription failures stop automatic reconnect after six attempts
[8/27] tests/browser.spec.ts:149:1 › keyboard alone reaches dialogs, pane selection, history and copy after process exit
[9/27] tests/browser.spec.ts:159:1 › a pending first commit keeps select-all disabled and never focuses an unpainted terminal
[10/27] tests/browser.spec.ts:168:1 › malformed native wide-cell layout closes without rendering or ACK
[11/27] tests/browser.spec.ts:177:1 › workspace tabs add, split, name, reorder and close real panes
[12/27] tests/browser.spec.ts:199:1 › a delayed created pane deleted by another client never leaves the browser on a missing selection
[13/27] tests/browser.spec.ts:212:1 › a delayed add result preserves a manually focused inactive tab after closing the pending dialog
[14/27] tests/browser.spec.ts:223:1 › keyboard alone manages tabs and panes in a narrow viewport without leaking UI keys
[15/27] tests/browser.spec.ts:237:1 › stale dialog targets and malformed topology replies stay visible without retargeting a pane
[16/27] tests/browser.spec.ts:250:1 › a failed late reply keeps a different tab focus and never resends an accepted add
[17/27] tests/browser.spec.ts:259:1 › closing a tab rechecks a changed confirmation set before sending any close
[18/27] tests/browser.spec.ts:270:1 › the server rejects an unseen changed close set before any pane exits and the UI asks again
[19/27] tests/browser.spec.ts:284:1 › a delayed native close event cannot clear a newly reopened confirmation
[20/27] tests/browser.spec.ts:292:1 › nested panes retain their own output, splitter preview cancels, and zoom restores running panes
[21/27] tests/browser.spec.ts:334:1 › real 9, 32 and 64 panes render individually and a slow tail retires before 63 paced unsubscriptions
[22/27] tests/browser.spec.ts:383:1 › a delayed pane status and first paint preserve a newer keyboard focus on an inactive tab
[23/27] tests/browser.spec.ts:396:1 › a hidden status HTTP read aborts before it can block another panes in-flight unsubscribe
[24/27] tests/browser.spec.ts:418:1 › pane mouse and paste ownership survives remote focus, remote zoom and narrow keyboard selection
[25/27] tests/browser.spec.ts:442:1 › a delayed zoom reply keeps a later keyboard focus on an inactive tab
[26/27] tests/browser.spec.ts:454:1 › closing the selected pane retains the surviving terminal widget and its input ownership
[27/27] tests/browser.spec.ts:466:1 › an accepted resize reports its original pane and run after switching tabs
  27 passed (2.1m)
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && CARGO_TARGET_DIR=/tmp/soda-native-live-external-omw5fkrr/worktree/target ./scripts/smoke --topology

running 4 tests
....
test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.96s

smoke: pass (exit 0, 17 本)

```

## 未検証の穴
このleafの最終runnerにはskipなし。Linux隔離fixtureでのcurrent機能結線であり、正式PSS/CPU/latency比較や3OS実機を代替しない。親T11/T12に残る。画像/ファイル/ask/display/全設定/agent等の親T6/T8残scopeは未完了。

## 途中失敗の証跡
次は修正・試験追随前に実際に観測した生出力。最終合否へ混ぜない。partial t3-browser.txtのexit130は調整のため中断した未完了runで、成功/skipとして計上しない。

<details><summary>t1-server.txt</summary>

```text
$ cargo test -p sodashitsu-server
   Compiling sodashitsu-server v0.1.0 (/workspaces/sodashiitsu-rust/crates/server)
error[E0502]: cannot borrow `subscriptions` as mutable because it is also borrowed as immutable
   --> crates/server/src/runtime/ws.rs:642:9
    |
642 |         subscriptions[1].last = Some(subscriptions[1].receiver.borrow().clone());
    |         ^^^^^^^^^^^^^                ----------------------------------         - ... and the immutable borrow might be used here, when that temporary is dropped and runs the destructor for type `tokio::sync::watch::Ref<'_, std::sync::Arc<runtime::panes::render::Observation>>`
    |         |                            |
    |         |                            immutable borrow occurs here
    |         |                            a temporary with access to the immutable borrow is created here ...
    |         mutable borrow occurs here

For more information about this error, try `rustc --explain E0502`.
error: could not compile `sodashitsu-server` (lib test) due to 1 previous error
warning: build failed, waiting for other jobs to finish...

```

</details>

<details><summary>t2-budget-unit.txt</summary>

```text
$ pnpm --dir web test
$ vitest run

 RUN  v5.0.1 /workspaces/sodashiitsu-rust/web

 ❯ tests/protocol.test.ts (34 tests | 1 failed) 36ms
   × accounts for pending and retained row payloads and releases them on clear or a new run 6ms

⎯⎯⎯⎯⎯⎯⎯ Failed Tests 1 ⎯⎯⎯⎯⎯⎯⎯

 FAIL  tests/protocol.test.ts > accounts for pending and retained row payloads and releases them on clear or a new run
AssertionError: expected 7904 to be 7906 // Object.is equality

- Expected
+ Received

- 7906
+ 7904

 ❯ tests/protocol.test.ts:85:69
     83|  apply(m,commit());const current=m.retainedBytes;expect(current).toBeG…
     84|  apply(m,header('2','1'));expect(m.retainedBytes).toBeGreaterThan(curr…
     85|  apply(m,rows([],'2'));apply(m,commit('2'));expect(m.retainedBytes).to…
       |                                                                     ^
     86|  m.clear();expect(m.retainedBytes).toBe(0);m.expect(P,R);complete(m);e…
     87| });

⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯[1/1]⎯


 Test Files  1 failed | 5 passed (6)
      Tests  1 failed | 84 passed (85)
   Start at  00:57:42
   Duration  388ms (transform 66%, tests 22%, import 10%, worker 2%)

[ELIFECYCLE] Test failed. See above for more details.

```

</details>

<details><summary>t2-final-unit.txt</summary>

```text
$ pnpm --dir web test
$ vitest run

 RUN  v5.0.1 /workspaces/sodashiitsu-rust/web

 ❯ tests/protocol.test.ts (34 tests | 1 failed) 36ms
   × accounts for pending and retained row payloads and releases them on clear or a new run 7ms

⎯⎯⎯⎯⎯⎯⎯ Failed Tests 1 ⎯⎯⎯⎯⎯⎯⎯

 FAIL  tests/protocol.test.ts > accounts for pending and retained row payloads and releases them on clear or a new run
AssertionError: expected 7904 to be +0 // Object.is equality

- Expected
+ Received

- 0
+ 7904

 ❯ tests/protocol.test.ts:86:36
     84|  apply(m,header('2','1'));expect(m.retainedBytes).toBeGreaterThan(curr…
     85|  apply(m,rows([],'2'));apply(m,commit('2'));expect(m.retainedBytes).to…
     86|  m.clear();expect(m.retainedBytes).toBe(0);m.expect(P,R);complete(m);e…
       |                                    ^
     87| });
     88|

⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯[1/1]⎯


 Test Files  1 failed | 5 passed (6)
      Tests  1 failed | 86 passed (87)
   Start at  00:58:21
   Duration  345ms (transform 61%, tests 23%, import 14%, worker 2%)

[ELIFECYCLE] Test failed. See above for more details.

```

</details>

<details><summary>t2-browser.txt</summary>

```text
$ pnpm --dir web test:browser
$ playwright test

Running 19 tests using 1 worker

(node:2744239) Warning: The 'NO_COLOR' env is ignored due to the 'FORCE_COLOR' env being set.
(Use `node --trace-warnings ...` to show where the warning was created)


[1/19] tests/browser.spec.ts:39:1 › login, cancel, shell, native Unicode/IME/clipboard, focus and narrow geometry
[2/19] tests/browser.spec.ts:65:1 › stop/cancel/new run/delete and normal restart keep UUIDs without adopting a process
[3/19] tests/browser.spec.ts:77:1 › network reconnect gets a new connection and never replays an old input batch
[4/19] tests/browser.spec.ts:86:1 › malformed current frames stop input until explicit reconnect; logout revokes the other tab
[5/19] tests/browser.spec.ts:95:1 › failed start and oversized paste are visible failures without an implicit fallback
[6/19] tests/browser.spec.ts:102:1 › actual VT history, attributes, alternate screen and enhanced input reach the same raw process
[7/19] tests/browser.spec.ts:141:1 › repeated subscription failures stop automatic reconnect after six attempts
[8/19] tests/browser.spec.ts:148:1 › keyboard alone reaches dialogs, pane selection, history and copy after process exit
[9/19] tests/browser.spec.ts:158:1 › a pending first commit keeps select-all disabled and never focuses an unpainted terminal
  1) tests/browser.spec.ts:158:1 › a pending first commit keeps select-all disabled and never focuses an unpainted terminal 

    Error: expect(locator).toHaveAttribute(expected) failed

    Locator: locator('.terminal-host')
    Expected: "true"
    Timeout: 8000ms
    Error: element(s) not found

    Call log:
      - Expect "toHaveAttribute" locator('.terminal-host') with timeout 8000ms
      - waiting for locator('.terminal-host')
        10 × locator resolved to <div aria-busy="false" class="terminal-host" aria-label="端末の出力と入力">…</div>
           - unexpected value "false"


      159 |  const wire=frames(page);let hold=false,holding=false;const queue:(string|Buffer)[]=[];let release=()=>{};
      160 |  await page.routeWebSocket('**/api/v1/ws',route=>{const server=route.connectToServer();route.onMessage(message=>server.send(message));server.onMessage(message=>{const value=JSON.parse(String(message));if(hold&&value.event==='terminal_commit')holding=true;if(holding)queue.push(message);else route.send(message);});release=()=>{hold=false;holding=false;for(const message of queue.splice(0))route.send(message);};});
    > 161 |  await login(page,soda);await create(page,soda);hold=true;await page.locator('.workspace-group button').click();await expect(page.locator('.terminal-host')).toHaveAttribute('aria-busy','true');await input(page).waitFor({state:'attached'});
          |                                                                                                                                                              ^
      162 |  expect(await page.getByRole('button',{name:'全選択',exact:true}).isDisabled()).toBe(true);expect(await input(page).evaluate(element=>document.activeElement===element)).toBe(false);
      163 |  await page.keyboard.type('DROP_ME',{delay:5});expect(wire.bytes().toString('utf8')).not.toContain('DROP_ME');release();await expect(page.locator('.terminal-host')).toHaveAttribute('aria-busy','false');await expect(input(page)).toBeFocused();await expect(page.getByRole('button',{name:'全選択',exact:true})).toBeEnabled();await command(page,"printf 'AFTER_PAINT\\n'",'AFTER_PAINT');
      164 | });
        at /workspaces/sodashiitsu-rust/web/tests/browser.spec.ts:161:158

    attachment #1: screenshot (image/png) ──────────────────────────────────────────────────────────
    test-results/browser-a-pending-first-co-9ce33-cuses-an-unpainted-terminal/test-failed-1.png
    ────────────────────────────────────────────────────────────────────────────────────────────────

    Error Context: test-results/browser-a-pending-first-co-9ce33-cuses-an-unpainted-terminal/error-context.md


(node:2745850) Warning: The 'NO_COLOR' env is ignored due to the 'FORCE_COLOR' env being set.
(Use `node --trace-warnings ...` to show where the warning was created)


[10/19] tests/browser.spec.ts:167:1 › malformed native wide-cell layout closes without rendering or ACK
[11/19] tests/browser.spec.ts:176:1 › workspace tabs add, split, name, reorder and close real panes
[12/19] tests/browser.spec.ts:198:1 › a delayed created pane deleted by another client never leaves the browser on a missing selection
[13/19] tests/browser.spec.ts:211:1 › a delayed add result preserves a manually focused inactive tab after closing the pending dialog
[14/19] tests/browser.spec.ts:222:1 › keyboard alone manages tabs and panes in a narrow viewport without leaking UI keys
[15/19] tests/browser.spec.ts:236:1 › stale dialog targets and malformed topology replies stay visible without retargeting a pane
[16/19] tests/browser.spec.ts:249:1 › a failed late reply keeps a different tab focus and never resends an accepted add
[17/19] tests/browser.spec.ts:258:1 › closing a tab rechecks a changed confirmation set before sending any close
[18/19] tests/browser.spec.ts:269:1 › the server rejects an unseen changed close set before any pane exits and the UI asks again
[19/19] tests/browser.spec.ts:283:1 › a delayed native close event cannot clear a newly reopened confirmation
  1 failed
    tests/browser.spec.ts:158:1 › a pending first commit keeps select-all disabled and never focuses an unpainted terminal 
  18 passed (1.4m)
[ELIFECYCLE] Command failed with exit code 1.

```

</details>

<details><summary>t2-r2-unit.txt</summary>

```text
$ pnpm --dir web test
$ vitest run

 RUN  v5.0.1 /workspaces/sodashiitsu-rust/web

 ❯ tests/client.test.ts (38 tests | 1 failed) 150ms
   × rejects malformed subscription acknowledgements 6ms

⎯⎯⎯⎯⎯⎯⎯ Failed Tests 1 ⎯⎯⎯⎯⎯⎯⎯

 FAIL  tests/client.test.ts > rejects malformed subscription acknowledgements
AssertionError: promise resolved "undefined" instead of rejecting

- Expected:
Error {
  "message": "rejected promise",
}

+ Received:
undefined

 ❯ tests/client.test.ts:157:32
    155|   const f=fixture();await f.ready();const s=f.sockets[0]!, original=s.…
    156|   s.handler=value=>value.method==='pane_subscribe'?queueMicrotask(()=>…
    157|   await expect(f.c.view([P],P)).rejects.toThrow('invalid current proto…
       |                                ^
    158| });
    159| it('does not report success for a malformed logout response',async()=>{

⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯[1/1]⎯


 Test Files  1 failed | 5 passed (6)
      Tests  1 failed | 90 passed (91)
   Start at  01:05:54
   Duration  369ms (transform 55%, tests 25%, import 18%, worker 2%)

[ELIFECYCLE] Test failed. See above for more details.

```

</details>

<details><summary>t3-build.txt</summary>

```text
$ pnpm --dir web build
$ vue-tsc --noEmit && vite build
src/App.vue(63,28): error TS2322: Type '"zoom_pane"' is not assignable to type '"add_tab" | "split_pane" | "close_pane" | "close_tab" | "rename_pane" | "rename_tab" | "move_tab"'.
src/App.vue(176,133): error TS2322: Type '"resize_split"' is not assignable to type '"add_tab" | "split_pane" | "close_pane" | "close_tab" | "rename_pane" | "rename_tab" | "move_tab"'.
src/App.vue(177,150): error TS2322: Type '"zoom_pane"' is not assignable to type '"add_tab" | "split_pane" | "close_pane" | "close_tab" | "rename_pane" | "rename_tab" | "move_tab"'.
[ELIFECYCLE] Command failed with exit code 2.

```

</details>

<details><summary>t3-full-browser.txt</summary>

```text
$ pnpm --dir web test:browser
$ playwright test

Running 20 tests using 1 worker

(node:2793554) Warning: The 'NO_COLOR' env is ignored due to the 'FORCE_COLOR' env being set.
(Use `node --trace-warnings ...` to show where the warning was created)


[1/20] tests/browser.spec.ts:40:1 › login, cancel, shell, native Unicode/IME/clipboard, focus and narrow geometry
[2/20] tests/browser.spec.ts:66:1 › stop/cancel/new run/delete and normal restart keep UUIDs without adopting a process
[3/20] tests/browser.spec.ts:78:1 › network reconnect gets a new connection and never replays an old input batch
[4/20] tests/browser.spec.ts:87:1 › malformed current frames stop input until explicit reconnect; logout revokes the other tab
[5/20] tests/browser.spec.ts:96:1 › failed start and oversized paste are visible failures without an implicit fallback
[6/20] tests/browser.spec.ts:103:1 › actual VT history, attributes, alternate screen and enhanced input reach the same raw process
[7/20] tests/browser.spec.ts:142:1 › repeated subscription failures stop automatic reconnect after six attempts
[8/20] tests/browser.spec.ts:149:1 › keyboard alone reaches dialogs, pane selection, history and copy after process exit
  1) tests/browser.spec.ts:149:1 › keyboard alone reaches dialogs, pane selection, history and copy after process exit 

    Error: expect(locator).toBeFocused() failed

    Locator:  getByRole('button', { name: '全選択', exact: true })
    Expected: focused
    Received: inactive
    Timeout:  8000ms

    Call log:
      - Expect "toBeFocused" getByRole('button', { name: '全選択', exact: true }) with timeout 8000ms
      - waiting for getByRole('button', { name: '全選択', exact: true })
        20 × locator resolved to <button>全選択</button>
           - unexpected value "inactive"


      154 |  await command(page,'i=0; while [ $i -lt 100 ]; do printf "KEY_HISTORY_%s\\n" "$i"; i=$((i+1)); done','KEY_HISTORY_99');const firstVisible=Math.min(...Array.from((await output(page).innerText()).matchAll(/KEY_HISTORY_(\d+)/g),m=>Number(m[1])));await input(page).press('Shift+PageUp');await expect(output(page)).not.toContainText('KEY_HISTORY_99');await expect.poll(async()=>Math.min(...Array.from((await output(page).innerText()).matchAll(/KEY_HISTORY_(\d+)/g),m=>Number(m[1])))).toBeLessThan(firstVisible);await expect(page.getByRole('alert')).toHaveCount(0);
      155 |  await command(page,"printf 'COPY_AFTER_EXIT\\n'; exit",'COPY_AFTER_EXIT');await expect(page.getByRole('button',{name:'起動',exact:true})).toBeEnabled();await context.grantPermissions(['clipboard-read','clipboard-write']);
    > 156 |  await input(page).press('Control+Shift+M');await expect(add).toBeFocused();await tabTo(page,page.getByRole('button',{name:'起動',exact:true}));await page.keyboard.press('Tab');await expect(page.getByRole('button',{name:'全選択',exact:true})).toBeFocused();await page.keyboard.press('Enter');await input(page).press('Control+Shift+C');await expect.poll(()=>page.evaluate(()=>navigator.clipboard.readText())).toContain('COPY_AFTER_EXIT');
          |                                                                                                                                                                                                                                               ^
      157 | });
      158 |
      159 | test('a pending first commit keeps select-all disabled and never focuses an unpainted terminal',async({page,soda})=>{
        at /workspaces/sodashiitsu-rust/web/tests/browser.spec.ts:156:239

    attachment #1: screenshot (image/png) ──────────────────────────────────────────────────────────
    test-results/browser-keyboard-alone-rea-8fe38-and-copy-after-process-exit/test-failed-1.png
    ────────────────────────────────────────────────────────────────────────────────────────────────

    Error Context: test-results/browser-keyboard-alone-rea-8fe38-and-copy-after-process-exit/error-context.md


(node:2795129) Warning: The 'NO_COLOR' env is ignored due to the 'FORCE_COLOR' env being set.
(Use `node --trace-warnings ...` to show where the warning was created)


[9/20] tests/browser.spec.ts:159:1 › a pending first commit keeps select-all disabled and never focuses an unpainted terminal
[10/20] tests/browser.spec.ts:168:1 › malformed native wide-cell layout closes without rendering or ACK
[11/20] tests/browser.spec.ts:177:1 › workspace tabs add, split, name, reorder and close real panes
[12/20] tests/browser.spec.ts:199:1 › a delayed created pane deleted by another client never leaves the browser on a missing selection
[13/20] tests/browser.spec.ts:212:1 › a delayed add result preserves a manually focused inactive tab after closing the pending dialog
[14/20] tests/browser.spec.ts:223:1 › keyboard alone manages tabs and panes in a narrow viewport without leaking UI keys
[15/20] tests/browser.spec.ts:237:1 › stale dialog targets and malformed topology replies stay visible without retargeting a pane
[16/20] tests/browser.spec.ts:250:1 › a failed late reply keeps a different tab focus and never resends an accepted add
[17/20] tests/browser.spec.ts:259:1 › closing a tab rechecks a changed confirmation set before sending any close
[18/20] tests/browser.spec.ts:270:1 › the server rejects an unseen changed close set before any pane exits and the UI asks again
[19/20] tests/browser.spec.ts:284:1 › a delayed native close event cannot clear a newly reopened confirmation
[20/20] tests/browser.spec.ts:292:1 › nested panes retain their own output, splitter preview cancels, and zoom restores running panes
  1 failed
    tests/browser.spec.ts:149:1 › keyboard alone reaches dialogs, pane selection, history and copy after process exit 
  19 passed (1.5m)
[ELIFECYCLE] Command failed with exit code 1.

```

</details>

<details><summary>t4-input-browser.txt</summary>

```text
$ pnpm --dir web test:browser --grep 'pane mouse and paste'
$ playwright test --grep 'pane mouse and paste'

Running 1 test using 1 worker

(node:2817555) Warning: The 'NO_COLOR' env is ignored due to the 'FORCE_COLOR' env being set.
(Use `node --trace-warnings ...` to show where the warning was created)


[1/1] tests/browser.spec.ts:418:1 › pane mouse and paste ownership survives remote focus, remote zoom and narrow keyboard selection
  1) tests/browser.spec.ts:418:1 › pane mouse and paste ownership survives remote focus, remote zoom and narrow keyboard selection 

    Error: expect(locator).toBeFocused() failed

    Locator:  getByLabel('このタブの入力先')
    Expected: focused
    Received: inactive
    Timeout:  8000ms

    Call log:
      - Expect "toBeFocused" getByLabel('このタブの入力先') with timeout 8000ms
      - waiting for getByLabel('このタブの入力先')
        20 × locator resolved to <select id="tab-pane-select" value="0c6f9ba8-61ae-4a80-8619-69331aac97ec">…</select>
           - unexpected value "inactive"


      435 |  await page.setViewportSize({width:390,height:728});await page.getByRole('button',{name:'分割表示に戻す',exact:true}).click();await expect(page.locator('.pane-surface')).toHaveCount(2);await expect(page.locator('.terminal-host[aria-busy=false]')).toHaveCount(2);
      436 |  const keyboardBefore=wire.sent.filter(frame=>frame.method==='pane_input').length;
    > 437 |  await page.keyboard.press('Shift+Tab');await page.keyboard.press('Shift+Tab');const selector=page.getByLabel('このタブの入力先');await expect(selector).toBeFocused();await page.keyboard.press('Home');await expect(activePane(page)).toHaveAttribute('data-pane-id',first);await expect(selector).toBeFocused();await page.keyboard.press('End');await expect(activePane(page)).toHaveAttribute('data-pane-id',second);await expect(selector).toBeFocused();expect(wire.sent.filter(frame=>frame.method==='pane_input')).toHaveLength(keyboardBefore);
          |                                                                                                                                                  ^
      438 |  expect(await page.evaluate(()=>document.body.scrollWidth<=innerWidth)).toBe(true);await page.screenshot({path:info.outputPath('multipane-narrow.png')});
      439 | });
      440 |
        at /workspaces/sodashiitsu-rust/web/tests/browser.spec.ts:437:146

    attachment #1: screenshot (image/png) ──────────────────────────────────────────────────────────
    test-results/browser-pane-mouse-and-pas-53cd5-d-narrow-keyboard-selection/test-failed-1.png
    ────────────────────────────────────────────────────────────────────────────────────────────────

    Error Context: test-results/browser-pane-mouse-and-pas-53cd5-d-narrow-keyboard-selection/error-context.md


  1 failed
    tests/browser.spec.ts:418:1 › pane mouse and paste ownership survives remote focus, remote zoom and narrow keyboard selection 
[ELIFECYCLE] Command failed with exit code 1.

```

</details>

<details><summary>t4-zoom-focus-before.txt</summary>

```text
$ pnpm --dir web test:browser --grep 'pane mouse and paste'
$ playwright test --grep 'pane mouse and paste'

Running 1 test using 1 worker

(node:2820006) Warning: The 'NO_COLOR' env is ignored due to the 'FORCE_COLOR' env being set.
(Use `node --trace-warnings ...` to show where the warning was created)


[1/1] tests/browser.spec.ts:418:1 › pane mouse and paste ownership survives remote focus, remote zoom and narrow keyboard selection
  1) tests/browser.spec.ts:418:1 › pane mouse and paste ownership survives remote focus, remote zoom and narrow keyboard selection 

    Error: expect(locator).toBeFocused() failed

    Locator:  getByRole('button', { name: '拡大', exact: true })
    Expected: focused
    Received: inactive
    Timeout:  8000ms

    Call log:
      - Expect "toBeFocused" getByRole('button', { name: '拡大', exact: true }) with timeout 8000ms
      - waiting for getByRole('button', { name: '拡大', exact: true })
        20 × locator resolved to <button class="quiet">拡大</button>
           - unexpected value "inactive"


      434 |  await input(page).click();await paste('SECOND');await expect(output(page)).toContainText(Buffer.from('\x1b[200~SECOND\x1b[201~').toString('hex'));expect((wire.sent.filter(frame=>frame.method==='pane_input').at(-1)!.params as {pane_id:string}).pane_id).toBe(second);
      435 |  await page.setViewportSize({width:390,height:728});await page.getByRole('button',{name:'分割表示に戻す',exact:true}).click();await expect(page.locator('.pane-surface')).toHaveCount(2);await expect(page.locator('.terminal-host[aria-busy=false]')).toHaveCount(2);
    > 436 |  await expect(page.getByRole('button',{name:'拡大',exact:true})).toBeFocused();
          |                                                                ^
      437 |  const keyboardBefore=wire.sent.filter(frame=>frame.method==='pane_input').length;
      438 |  await page.keyboard.press('Shift+Tab');await page.keyboard.press('Shift+Tab');const selector=page.getByLabel('このタブの入力先');await expect(selector).toBeFocused();await page.keyboard.press('Home');await expect(activePane(page)).toHaveAttribute('data-pane-id',first);await expect(selector).toBeFocused();await page.keyboard.press('End');await expect(activePane(page)).toHaveAttribute('data-pane-id',second);await expect(selector).toBeFocused();expect(wire.sent.filter(frame=>frame.method==='pane_input')).toHaveLength(keyboardBefore);
      439 |  expect(await page.evaluate(()=>document.body.scrollWidth<=innerWidth)).toBe(true);await page.screenshot({path:info.outputPath('multipane-narrow.png')});
        at /workspaces/sodashiitsu-rust/web/tests/browser.spec.ts:436:64

    attachment #1: screenshot (image/png) ──────────────────────────────────────────────────────────
    test-results/browser-pane-mouse-and-pas-53cd5-d-narrow-keyboard-selection/test-failed-1.png
    ────────────────────────────────────────────────────────────────────────────────────────────────

    Error Context: test-results/browser-pane-mouse-and-pas-53cd5-d-narrow-keyboard-selection/error-context.md


  1 failed
    tests/browser.spec.ts:418:1 › pane mouse and paste ownership survives remote focus, remote zoom and narrow keyboard selection 
[ELIFECYCLE] Command failed with exit code 1.

```

</details>

<details><summary>final-server.txt</summary>

```text
$ cargo test -p sodashitsu-server
   Compiling sodashitsu-server v0.1.0 (/workspaces/sodashiitsu-rust/crates/server)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 3.20s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-server/1a4d9732631a80d5/out/sodashitsu_server-1a4d9732631a80d5)

running 25 tests
test runtime::assets::tests::fixed_build_and_public_asset_whitelist ... ok
test auth::worker::tests::dropping_unpolled_worker_invalidates_owned_authority ... ok
test runtime::lifecycle::tests::login_window_and_fault_remain_bounded_and_sticky ... ok
test auth::state::worker_join_tests::aborted_cold_worker_is_not_reported_successful_by_later_joiners ... ok
test runtime::panes::render::tests::unchanged_ticks_have_no_sequence_increment_and_resume_never_rewinds_a_run ... ok
test runtime::panes::render::tests::observers_share_latest_rows_and_last_unsubscribe_releases_cache_without_pty_activity ... ok
test runtime::panes::render::tests::observation_budget_failure_closes_only_observers_and_parser_keeps_query_ownership ... ok
test runtime::ws::tests::json_writer_rejects_expansion_before_retaining_an_oversized_frame ... ok
test runtime::tls::tests::public_names_are_canonical_and_default_https_port_is_allowed ... ok
test runtime::ws::input_tests::native_input_is_bounded_canonical_base64url_and_opaque_bytes ... ok
test auth::state::worker_join_tests::cancelled_join_waiter_preserves_worker_and_joins_storage_drop ... ok
test runtime::tests::failed_manager_join_is_consumed_before_another_wait ... ok
test runtime::storage::tests::cancelled_io_keeps_process_lease_until_worker_settles ... ok
test runtime::ws::tests::one_unacknowledged_pane_blocks_display_only_and_ready_watches_rotate ... ok
test runtime::panes::owner::tests::unknown_child_outcome_keeps_namespace_closed_until_runtime_ownership_ends ... ok
test runtime::storage::tests::parallel_writers_wait_and_started_writer_cancellation_keeps_exclusion ... ok
test runtime::tests::disconnected_http_login_and_shutdown_keep_accepted_save_and_lease ... ok
test runtime::panes::owner::tests::aborted_pane_owner_stops_child_and_joins_independent_lease_owner ... ok
test runtime::panes::owner::tests::cold_result_drop_keeps_new_process_lease_until_independent_observer_settles ... ok
test runtime::panes::hub::topology::tests::queued_close_checks_latest_pane_set_before_any_process_cleanup ... ok
test runtime::tests::disconnected_workspace_create_and_shutdown_settle_child_domain_save_and_lease ... ok
test runtime::panes::hub::topology::tests::failed_close_save_does_not_publish_deleted_structure ... ok
test runtime::panes::hub::topology::tests::accepted_add_and_close_survive_callers_cancelled_while_saving ... ok
test runtime::panes::hub::topology::tests::failed_add_save_reaps_spawn_without_publishing_candidate ... ok
test runtime::tests::ws_input_wait_timeout_is_unknown_and_accepted_job_still_settles_once ... ok

test result: ok. 25 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 3.32s

     Running unittests src/bin/soda.rs (target/debug/build/sodashitsu-server/a05b8bf09c1cf491/out/soda-a05b8bf09c1cf491)

running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

     Running tests/auth_lifecycle.rs (target/debug/build/sodashitsu-server/3c6de10562fc5446/out/auth_lifecycle-3c6de10562fc5446)

running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

     Running tests/auth_values.rs (target/debug/build/sodashitsu-server/7b04b66c6c0d5218/out/auth_values-7b04b66c6c0d5218)

running 6 tests
test canonical_secret_verifier_and_redaction ... ok
test cookies_use_only_canonical_current_credentials ... ok
test uninitialized_credential_rejects_record_even_null_in_either_key_order ... ok
test invalid_schema_version_unknown_fields_and_records_are_rejected ... ok
test native_schema_roundtrip_and_required_fields ... ok
test storage_limits_and_exact_verifier_width ... ok

test result: ok. 6 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.07s

     Running tests/binary_args.rs (target/debug/build/sodashitsu-server/9ab0fae5a09f2c27/out/binary_args-9ab0fae5a09f2c27)

running 1 test
test invalid_flags_and_nonloopback_listeners_fail_before_creating_state ... ok

test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.02s

     Running tests/panes.rs (target/debug/build/sodashitsu-server/690c733c82671b9c/out/panes-690c733c82671b9c)

running 6 tests
test configured_slot_capacity_and_overcapacity_preflight_are_non_overwriting ... ok
test immediate_child_eof_flushes_pending_synchronized_output_into_final_screen ... ok
test native_domain_restart_preserves_uuid_and_explicit_start_without_importing_processes ... ok
test operation_auth_schema_geometry_and_spawn_failures_do_not_mutate_current_domain ... ok
test oversized_text_observation_is_bounded_without_faulting_the_pane_or_runtime ... ok
test real_workspace_pty_queries_resize_input_exit_start_remove_and_dynamic_state ... ok

test result: ok. 6 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.97s

     Running tests/runtime.rs (target/debug/build/sodashitsu-server/6ff1f1767f778bd3/out/runtime-6ff1f1767f778bd3)

running 7 tests
test invalid_current_files_permissions_and_symlinks_are_never_repaired ... ok
test duplicate_owner_and_drop_keep_normal_process_ownership ... ok
test host_origin_method_body_and_schema_are_rejected ... ok
test pending_and_active_websockets_share_the_finite_client_limit ... ok
test real_http_ws_logout_and_private_native_state ... ok
test native_uuid_restart_and_offline_credential_rotation ... ok
test embedded_web_assets_are_public_fixed_paths_with_browser_boundaries ... ok

test result: ok. 7 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.26s

     Running tests/terminal_stream.rs (target/debug/build/sodashitsu-server/9e6711bfb7bb1626/out/terminal_stream-9e6711bfb7bb1626)

running 9 tests
test client_close_handshake_is_completed_before_connection_capability_is_released ... ok
test current_ws_controls_keep_their_small_limit_when_raw_input_has_a_larger_frame_budget ... ok
test a_valid_session_cannot_use_another_sessions_live_connection_capability ... ok
test current_ws_input_uses_the_live_connection_and_native_run_and_rejects_bad_payloads ... ok
test native_restart_keeps_uuid_but_rejects_old_connection_and_run_without_adopting_a_child ... ok
test continuous_native_snapshots_two_observers_partial_utf8_idle_sync_alt_resize_and_eof ... ok
test unacknowledged_display_is_bounded_and_closed_while_another_client_and_pty_continue ... ok
test reconnect_run_fences_missing_headers_and_revocation_do_not_restart_or_cross_runs ... FAILED
test subscription_capacity_unsubscribe_and_future_ack_are_explicit_and_do_not_stop_children ... ok

failures:

---- reconnect_run_fences_missing_headers_and_revocation_do_not_restart_or_cross_runs stdout ----

thread 'reconnect_run_fences_missing_headers_and_revocation_do_not_restart_or_cross_runs' (2857346) panicked at crates/server/tests/terminal_stream.rs:209:14:
stream event timeout: Elapsed(())
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    reconnect_run_fences_missing_headers_and_revocation_do_not_restart_or_cross_runs

test result: FAILED. 8 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out; finished in 7.60s

error: test failed, to rerun pass `-p sodashitsu-server --test terminal_stream`

```

</details>

## 意図した負対照の生出力
各fixだけを外して失敗を確認し、source SHA exact復元とpositiveを確認した。browser向けはbaseline/fixedそれぞれでVue/Rustを実build。restoration JSONとdriverを本workへ保持する。filterによる対象外caseのskip/filteredは最終受入のskipではない。

<details><summary>negative-clear-budget.txt</summary>

```text
$ pnpm --dir web exec vitest run tests/protocol.test.ts -t 'accounts for pending'

 RUN  v5.0.1 /workspaces/sodashiitsu-rust/web

 ❯ tests/protocol.test.ts (34 tests | 1 failed | 33 skipped) 10ms
   × accounts for pending and retained row payloads and releases them on clear or a new run 9ms

⎯⎯⎯⎯⎯⎯⎯ Failed Tests 1 ⎯⎯⎯⎯⎯⎯⎯

 FAIL  tests/protocol.test.ts > accounts for pending and retained row payloads and releases them on clear or a new run
AssertionError: expected 7904 to be +0 // Object.is equality

- Expected
+ Received

- 0
+ 7904

 ❯ tests/protocol.test.ts:86:36
     84|  apply(m,header('2','1'));expect(m.retainedBytes).toBeGreaterThan(curr…
     85|  apply(m,rows([],'2'));apply(m,commit('2'));expect(m.retainedBytes).to…
     86|  m.clear();expect(m.retainedBytes).toBe(0);m.expect(P,R);complete(m);e…
       |                                    ^
     87| });
     88|

⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯[1/1]⎯


 Test Files  1 failed (1)
      Tests  1 failed | 33 skipped (34)
   Start at  00:58:44
   Duration  176ms (transform 70%, import 16%, tests 11%, worker 3%)


```

</details>

<details><summary>negative-drain-priority.txt</summary>

```text
$ pnpm --dir web exec vitest run tests/client.test.ts -t 'cancels a hidden paint'

 RUN  v5.0.1 /workspaces/sodashiitsu-rust/web

 ❯ tests/client.test.ts (37 tests | 1 failed | 36 skipped) 60ms
   × cancels a hidden paint and retires the in-flight tail before 64 paced unsubscriptions 59ms

⎯⎯⎯⎯⎯⎯⎯ Failed Tests 1 ⎯⎯⎯⎯⎯⎯⎯

 FAIL  tests/client.test.ts > cancels a hidden paint and retires the in-flight tail before 64 paced unsubscriptions
AssertionError: expected '77777777-7777-4777-8777-000000000001' to be '77777777-7777-4777-8777-000000000064' // Object.is equality

Expected: "77777777-7777-4777-8777-000000000064"
Received: "77777777-7777-4777-8777-000000000001"

 ❯ tests/client.test.ts:310:83
    308|  f.setSleep(ms=>new Promise(resolve=>setTimeout(resolve,ms)));
    309|  const removing=f.c.view([],null);await tick();await vi.advanceTimersB…
    310|  expect(socket.sent.filter(v=>v.method==='pane_unsubscribe')[0]!.param…
       |                                                                                   ^
    311|  await vi.advanceTimersByTimeAsync(6000);await removing;paint();await …
    312|  expect(f.c.phase).toBe('ready');expect(f.c.statuses.size).toBe(0);exp…

⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯[1/1]⎯


 Test Files  1 failed (1)
      Tests  1 failed | 36 skipped (37)
   Start at  01:03:09
   Duration  267ms (transform 55%, tests 35%, import 9%, worker 1%)


```

</details>

<details><summary>negative-drain-paint.txt</summary>

```text
$ pnpm --dir web exec vitest run tests/client.test.ts -t 'cancels a hidden paint'

 RUN  v5.0.1 /workspaces/sodashiitsu-rust/web

(node:2769446) PromiseRejectionHandledWarning: Promise rejection was handled asynchronously (rejection id: 3)
(Use `node --trace-warnings ...` to show where the warning was created)
 ❯ tests/client.test.ts (37 tests | 1 failed | 36 skipped) 55ms
   × cancels a hidden paint and retires the in-flight tail before 64 paced unsubscriptions 54ms

⎯⎯⎯⎯⎯⎯⎯ Failed Tests 1 ⎯⎯⎯⎯⎯⎯⎯

 FAIL  tests/client.test.ts > cancels a hidden paint and retires the in-flight tail before 64 paced unsubscriptions
Error: outcome_unknown
 ❯ Client.clear src/client.ts:96:90
     94|     const socket = this.socket; this.socket = null; this.connection = …
     95|     if (socket) { socket.onmessage = null; socket.onclose = null; sock…
     96|     for (const value of this.pending.values()) { clearTimeout(value.ti…
       |                                                                                          ^
     97|     this.pending.clear(); this.controls = Promise.resolve(); this.cont…
     98|     for (const [pane, entry] of this.entries) this.release(pane, entry…
 ❯ Client.protocol src/client.ts:170:31
 ❯ src/client.ts:157:60

⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯[1/1]⎯

⎯⎯⎯⎯⎯⎯ Unhandled Errors ⎯⎯⎯⎯⎯⎯

Vitest caught 1 unhandled error during the test run.
This might cause false positive tests. Resolve unhandled errors to make sure your tests are not affected.

⎯⎯⎯⎯ Unhandled Rejection ⎯⎯⎯⎯⎯
Error: outcome_unknown
 ❯ Client.clear src/client.ts:96:90
     94|     const socket = this.socket; this.socket = null; this.connection = …
     95|     if (socket) { socket.onmessage = null; socket.onclose = null; sock…
     96|     for (const value of this.pending.values()) { clearTimeout(value.ti…
       |                                                                                          ^
     97|     this.pending.clear(); this.controls = Promise.resolve(); this.cont…
     98|     for (const [pane, entry] of this.entries) this.release(pane, entry…
 ❯ Client.protocol src/client.ts:170:31
 ❯ src/client.ts:157:60

⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯
Serialized Error: { code: 'outcome_unknown' }
This error originated in "tests/client.test.ts" test file. It doesn't mean the error was thrown inside the file itself, but while it was running.
The last test to run before this error was "cancels a hidden paint and retires the in-flight tail before 64 paced unsubscriptions". This means either:
- the error was thrown while Vitest was running this test, or
- the error was thrown after the test completed, and this was the most recent test at that point.
⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯


 Test Files  1 failed (1)
      Tests  1 failed | 36 skipped (37)
     Errors  1 error
   Start at  01:03:09
   Duration  251ms (transform 58%, tests 32%, import 9%, worker 1%)


```

</details>

<details><summary>negative-retry-entry.txt</summary>

```text
$ pnpm --dir web exec vitest run tests/client.test.ts -t 'retries a temporary|retires an uncertain'

 RUN  v5.0.1 /workspaces/sodashiitsu-rust/web

 ❯ tests/client.test.ts (37 tests | 2 failed | 35 skipped) 30ms
   × retries a temporary status failure when the same pane is selected again 25ms
   × retires an uncertain subscription and obtains a fresh model on explicit retry 3ms

⎯⎯⎯⎯⎯⎯⎯ Failed Tests 2 ⎯⎯⎯⎯⎯⎯⎯

 FAIL  tests/client.test.ts > retries a temporary status failure when the same pane is selected again
AssertionError: expected undefined to be '11111111-1111-4111-8111-111111111111' // Object.is equality

- Expected:
"11111111-1111-4111-8111-111111111111"

+ Received:
undefined

 ❯ tests/client.test.ts:318:65
    316|  f.setHttp(()=>{if(!failed){failed=true;return new Response('',{status…
    317|  await expect(f.c.view([P],P)).rejects.toEqual(new OperationError('una…
    318|  await f.c.view([P],P);await tick();expect(f.c.status?.pane_id).toBe(P…
       |                                                                 ^
    319| });
    320| it('retires an uncertain subscription and obtains a fresh model on exp…

⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯[1/2]⎯

 FAIL  tests/client.test.ts > retires an uncertain subscription and obtains a fresh model on explicit retry
AssertionError: expected [] to have a length of 1 but got +0

- Expected
+ Received

- 1
+ 0

 ❯ tests/client.test.ts:324:130


⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯[2/2]⎯


 Test Files  1 failed (1)
      Tests  2 failed | 35 skipped (37)
   Start at  01:03:10
   Duration  219ms (transform 62%, tests 22%, import 14%, worker 2%)


```

</details>

<details><summary>negative-status-cancel.txt</summary>

```text
$ pnpm --dir web exec vitest run tests/client.test.ts -t 'retires an in-flight pane while'

 RUN  v5.0.1 /workspaces/sodashiitsu-rust/web

 ❯ tests/client.test.ts (38 tests | 1 failed | 37 skipped) 29ms
   × retires an in-flight pane while a different pending status read is cancelled 28ms

⎯⎯⎯⎯⎯⎯⎯ Failed Tests 1 ⎯⎯⎯⎯⎯⎯⎯

 FAIL  tests/client.test.ts > retires an in-flight pane while a different pending status read is cancelled
AssertionError: expected [] to deeply equal [ Array(1) ]

- Expected
+ Received

- [
-   "11111111-1111-4111-8111-111111111111",
- ]
+ []

 ❯ tests/client.test.ts:334:141


⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯[1/1]⎯


 Test Files  1 failed (1)
      Tests  1 failed | 37 skipped (38)
   Start at  01:06:12
   Duration  211ms (transform 66%, tests 21%, import 11%, worker 2%)


```

</details>

<details><summary>negative-pointer-owner-browser.txt</summary>

```text
$ pnpm --dir web test:browser --grep 'nested panes'
$ playwright test --grep 'nested panes'

Running 1 test using 1 worker

(node:2805286) Warning: The 'NO_COLOR' env is ignored due to the 'FORCE_COLOR' env being set.
(Use `node --trace-warnings ...` to show where the warning was created)


[1/1] tests/browser.spec.ts:292:1 › nested panes retain their own output, splitter preview cancels, and zoom restores running panes
  1) tests/browser.spec.ts:292:1 › nested panes retain their own output, splitter preview cancels, and zoom restores running panes 

    Error: expect(received).toBeGreaterThan(expected)

    Expected: > 0.5
    Received:   0.48

    Call Log:
    - Timeout 8000ms exceeded while waiting on the predicate

      314 |  const other=page.getByRole('separator').nth(1),box=(await separator.boundingBox())!,inputBefore=wire.bytes();
      315 |  await other.focus();await page.mouse.move(box.x+4,box.y+box.height/2);await page.mouse.down();await page.mouse.move(box.x+74,box.y+box.height/2,{steps:6});await page.mouse.up();
    > 316 |  await expect.poll(async()=>{const layout=(await state(page,soda)).snapshot.workspaces[0]!.tabs[0]!.layout;return layout.kind==='split'?layout.ratio:0;}).toBeGreaterThan(0.5);expect(errors).toEqual([]);
          |                                                                                                                                                           ^
      317 |  const saved=(await state(page,soda)).snapshot.workspaces[0]!.tabs[0]!.layout;if(saved.kind!=='split')throw Error('expected split');
      318 |  const beforeCancel=edits.length,bar=(await separator.boundingBox())!;
      319 |  await other.focus();await page.mouse.move(bar.x+4,bar.y+bar.height/2);await page.mouse.down();await page.mouse.move(bar.x-40,bar.y+bar.height/2,{steps:4});await page.keyboard.press('Escape');await page.mouse.up();
        at /workspaces/sodashiitsu-rust/web/tests/browser.spec.ts:316:155

    attachment #1: screenshot (image/png) ──────────────────────────────────────────────────────────
    test-results/browser-nested-panes-retai-715c2-zoom-restores-running-panes/test-failed-1.png
    ────────────────────────────────────────────────────────────────────────────────────────────────

    Error Context: test-results/browser-nested-panes-retai-715c2-zoom-restores-running-panes/error-context.md


  1 failed
    tests/browser.spec.ts:292:1 › nested panes retain their own output, splitter preview cancels, and zoom restores running panes 
[ELIFECYCLE] Command failed with exit code 1.

```

</details>

<details><summary>negative-zoom-restore-browser.txt</summary>

```text
$ pnpm --dir web test:browser --grep 'pane mouse and paste'
$ playwright test --grep 'pane mouse and paste'

Running 1 test using 1 worker

(node:2828574) Warning: The 'NO_COLOR' env is ignored due to the 'FORCE_COLOR' env being set.
(Use `node --trace-warnings ...` to show where the warning was created)


[1/1] tests/browser.spec.ts:418:1 › pane mouse and paste ownership survives remote focus, remote zoom and narrow keyboard selection
  1) tests/browser.spec.ts:418:1 › pane mouse and paste ownership survives remote focus, remote zoom and narrow keyboard selection 

    Error: expect(locator).toBeFocused() failed

    Locator:  getByRole('button', { name: '拡大', exact: true })
    Expected: focused
    Received: inactive
    Timeout:  8000ms

    Call log:
      - Expect "toBeFocused" getByRole('button', { name: '拡大', exact: true }) with timeout 8000ms
      - waiting for getByRole('button', { name: '拡大', exact: true })
        20 × locator resolved to <button class="quiet">拡大</button>
           - unexpected value "inactive"


      434 |  await input(page).click();await paste('SECOND');await expect(output(page)).toContainText(Buffer.from('\x1b[200~SECOND\x1b[201~').toString('hex'));expect((wire.sent.filter(frame=>frame.method==='pane_input').at(-1)!.params as {pane_id:string}).pane_id).toBe(second);
      435 |  await page.setViewportSize({width:390,height:728});await page.getByRole('button',{name:'分割表示に戻す',exact:true}).click();await expect(page.locator('.pane-surface')).toHaveCount(2);await expect(page.locator('.terminal-host[aria-busy=false]')).toHaveCount(2);
    > 436 |  await expect(page.getByRole('button',{name:'拡大',exact:true})).toBeFocused();
          |                                                                ^
      437 |  const keyboardBefore=wire.sent.filter(frame=>frame.method==='pane_input').length;
      438 |  await page.keyboard.press('Shift+Tab');await page.keyboard.press('Shift+Tab');const selector=page.getByLabel('このタブの入力先');await expect(selector).toBeFocused();await page.keyboard.press('Home');await expect(activePane(page)).toHaveAttribute('data-pane-id',first);await expect(selector).toBeFocused();await page.keyboard.press('End');await expect(activePane(page)).toHaveAttribute('data-pane-id',second);await expect(selector).toBeFocused();expect(wire.sent.filter(frame=>frame.method==='pane_input')).toHaveLength(keyboardBefore);
      439 |  expect(await page.evaluate(()=>document.body.scrollWidth<=innerWidth)).toBe(true);await page.screenshot({path:info.outputPath('multipane-narrow.png')});
        at /workspaces/sodashiitsu-rust/web/tests/browser.spec.ts:436:64

    attachment #1: screenshot (image/png) ──────────────────────────────────────────────────────────
    test-results/browser-pane-mouse-and-pas-53cd5-d-narrow-keyboard-selection/test-failed-1.png
    ────────────────────────────────────────────────────────────────────────────────────────────────

    Error Context: test-results/browser-pane-mouse-and-pas-53cd5-d-narrow-keyboard-selection/error-context.md


  1 failed
    tests/browser.spec.ts:418:1 › pane mouse and paste ownership survives remote focus, remote zoom and narrow keyboard selection 
[ELIFECYCLE] Command failed with exit code 1.

```

</details>

<details><summary>negative-zoom-attention-browser.txt</summary>

```text
$ pnpm --dir web test:browser --grep 'delayed zoom reply'
$ playwright test --grep 'delayed zoom reply'

Running 1 test using 1 worker

(node:2835429) Warning: The 'NO_COLOR' env is ignored due to the 'FORCE_COLOR' env being set.
(Use `node --trace-warnings ...` to show where the warning was created)


[1/1] tests/browser.spec.ts:442:1 › a delayed zoom reply keeps a later keyboard focus on an inactive tab
  1) tests/browser.spec.ts:442:1 › a delayed zoom reply keeps a later keyboard focus on an inactive tab 

    Error: expect(locator).toBeFocused() failed

    Locator:  locator('#tab-fd66c3c9-2de2-44d0-8ea9-354a8acad874')
    Expected: focused
    Received: inactive
    Timeout:  8000ms

    Call log:
      - Expect "toBeFocused" locator('#tab-fd66c3c9-2de2-44d0-8ea9-354a8acad874') with timeout 8000ms
      - waiting for locator('#tab-fd66c3c9-2de2-44d0-8ea9-354a8acad874')
        20 × locator resolved to <button role="tab" type="button" tabindex="-1" aria-selected="false" id="tab-fd66c3c9-2de2-44d0-8ea9-354a8acad874" aria-controls="panel-fd66c3c9-2de2-44d0-8ea9-354a8acad874">…</button>
           - unexpected value "inactive"


      449 |  await page.getByRole('button',{name:'拡大',exact:true}).click();await expect.poll(()=>held).toBe(true);await expect(page.locator('.pane-surface')).toHaveCount(1);
      450 |  const selectedTab=page.locator(`#tab-${selected.id}`),originalTab=page.locator(`#tab-${original.id}`);
    > 451 |  await tabTo(page,selectedTab);await page.keyboard.press('Home');await expect(originalTab).toBeFocused();release();await expect(page.getByRole('button',{name:'分割表示に戻す',exact:true})).toBeEnabled();await expect(originalTab).toBeFocused();await expect(selectedTab).toHaveAttribute('aria-selected','true');
          |                                                                                                                                                                                                                               ^
      452 | });
      453 |
        at /workspaces/sodashiitsu-rust/web/tests/browser.spec.ts:451:223

    attachment #1: screenshot (image/png) ──────────────────────────────────────────────────────────
    test-results/browser-a-delayed-zoom-rep-41f58-rd-focus-on-an-inactive-tab/test-failed-1.png
    ────────────────────────────────────────────────────────────────────────────────────────────────

    Error Context: test-results/browser-a-delayed-zoom-rep-41f58-rd-focus-on-an-inactive-tab/error-context.md


  1 failed
    tests/browser.spec.ts:442:1 › a delayed zoom reply keeps a later keyboard focus on an inactive tab 
[ELIFECYCLE] Command failed with exit code 1.

```

</details>

<details><summary>negative-program-ready.txt</summary>

```text
$ cargo test -p sodashitsu-server --test terminal_stream reconnect_run_fences_missing_headers_and_revocation_do_not_restart_or_cross_runs
   Compiling sodashitsu-server v0.1.0 (/workspaces/sodashiitsu-rust/crates/server)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 1.49s
     Running tests/terminal_stream.rs (target/debug/build/sodashitsu-server/9e6711bfb7bb1626/out/terminal_stream-9e6711bfb7bb1626)

running 1 test
test reconnect_run_fences_missing_headers_and_revocation_do_not_restart_or_cross_runs ... FAILED

failures:

---- reconnect_run_fences_missing_headers_and_revocation_do_not_restart_or_cross_runs stdout ----

thread 'reconnect_run_fences_missing_headers_and_revocation_do_not_restart_or_cross_runs' (2865065) panicked at crates/server/tests/terminal_stream.rs:211:14:
stream event timeout: Elapsed(())
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    reconnect_run_fences_missing_headers_and_revocation_do_not_restart_or_cross_runs

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 8 filtered out; finished in 7.04s

error: test failed, to rerun pass `-p sodashitsu-server --test terminal_stream`

```

</details>

<details><summary>negative-observation-reason.txt</summary>

```text
$ pnpm --dir web exec vitest run tests/client.test.ts -t 'enforces the aggregate model budget'

 RUN  v5.0.1 /workspaces/sodashiitsu-rust/web

 ❯ tests/client.test.ts (38 tests | 1 failed | 37 skipped) 30ms
   × enforces the aggregate model budget and inhibits input before acknowledging more data 29ms

⎯⎯⎯⎯⎯⎯⎯ Failed Tests 1 ⎯⎯⎯⎯⎯⎯⎯

 FAIL  tests/client.test.ts > enforces the aggregate model budget and inhibits input before acknowledging more data
AssertionError: expected 'protocol_error' to be 'observation_limit' // Object.is equality

Expected: "observation_limit"
Received: "protocol_error"

 ❯ tests/client.test.ts:286:121


⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯[1/1]⎯


 Test Files  1 failed (1)
      Tests  1 failed | 37 skipped (38)
   Start at  01:38:19
   Duration  321ms (transform 68%, tests 20%, import 10%, worker 2%)


```

</details>

## test R1 外部smokeの差し戻し
外部b76cc7aの--webは24成功/1失敗。narrow keyboardのclose後に出力は残るがinput focusが戻らない。configはexact復元・external clean。受入保留しcodingで修正する。

```text
$ python3 /tmp/soda-multipane-external-smoke.py
smoke: 20261115-native-web-multipane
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
config smoke: user/project/root/digest/approve/deny/revoke/disabled/reload/future preservation passed; no extension executed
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
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && CARGO_TARGET_DIR=/tmp/soda-native-live-external-omw5fkrr/worktree/target ./scripts/smoke --web

Running 25 tests using 1 worker

(node:2886080) Warning: The 'NO_COLOR' env is ignored due to the 'FORCE_COLOR' env being set.
(Use `node --trace-warnings ...` to show where the warning was created)


[1/25] tests/browser.spec.ts:40:1 › login, cancel, shell, native Unicode/IME/clipboard, focus and narrow geometry
[2/25] tests/browser.spec.ts:66:1 › stop/cancel/new run/delete and normal restart keep UUIDs without adopting a process
[3/25] tests/browser.spec.ts:78:1 › network reconnect gets a new connection and never replays an old input batch
[4/25] tests/browser.spec.ts:87:1 › malformed current frames stop input until explicit reconnect; logout revokes the other tab
[5/25] tests/browser.spec.ts:96:1 › failed start and oversized paste are visible failures without an implicit fallback
[6/25] tests/browser.spec.ts:103:1 › actual VT history, attributes, alternate screen and enhanced input reach the same raw process
[7/25] tests/browser.spec.ts:142:1 › repeated subscription failures stop automatic reconnect after six attempts
[8/25] tests/browser.spec.ts:149:1 › keyboard alone reaches dialogs, pane selection, history and copy after process exit
[9/25] tests/browser.spec.ts:159:1 › a pending first commit keeps select-all disabled and never focuses an unpainted terminal
[10/25] tests/browser.spec.ts:168:1 › malformed native wide-cell layout closes without rendering or ACK
[11/25] tests/browser.spec.ts:177:1 › workspace tabs add, split, name, reorder and close real panes
[12/25] tests/browser.spec.ts:199:1 › a delayed created pane deleted by another client never leaves the browser on a missing selection
[13/25] tests/browser.spec.ts:212:1 › a delayed add result preserves a manually focused inactive tab after closing the pending dialog
[14/25] tests/browser.spec.ts:223:1 › keyboard alone manages tabs and panes in a narrow viewport without leaking UI keys
  1) tests/browser.spec.ts:223:1 › keyboard alone manages tabs and panes in a narrow viewport without leaking UI keys 

    Error: expect(locator).toBeFocused() failed

    Locator:  locator('.pane-surface[data-active=true]').getByLabel('端末への入力', { exact: true })
    Expected: focused
    Received: inactive
    Timeout:  8000ms

    Call log:
      - Expect "toBeFocused" locator('.pane-surface[data-active=true]').getByLabel('端末への入力', { exact: true }) with timeout 8000ms
      - waiting for locator('.pane-surface[data-active=true]').getByLabel('端末への入力', { exact: true })
        20 × locator resolved to <textarea tabindex="0" autocorrect="off" spellcheck="false" aria-label="端末への入力" autocapitalize="off" aria-multiline="false" class="xterm-helper-textarea"></textarea>
           - unexpected value "inactive"


      231 |  await expect.poll(()=>page.evaluate(()=>document.documentElement.scrollWidth)).toBeLessThanOrEqual(390);await page.screenshot({path:info.outputPath('workspace-controls-mobile.png')});expect(wire.bytes().length).toBe(before);
      232 |  await page.keyboard.press('Shift+Tab');await page.keyboard.press('Shift+Tab');await page.keyboard.press('Shift+Tab');await expect(page.getByRole('button',{name:'タブを後へ',exact:true})).toBeFocused();await page.keyboard.press('Enter');await expect(page.getByRole('tab',{selected:true})).toBeFocused();
    > 233 |  await tabTo(page,page.getByRole('button',{name:'ペインを閉じる',exact:true}));await page.keyboard.press('Enter');await expect(page.getByRole('button',{name:'取り消し',exact:true})).toBeFocused();await page.keyboard.press('Escape');await expect(page.getByRole('button',{name:'ペインを閉じる',exact:true})).toBeFocused();await page.keyboard.press('Enter');await page.keyboard.press('Tab');await page.keyboard.press('Enter');await expect(output(page)).toContainText('KEYBOARD_ORIGINAL');await expect(input(page)).toBeFocused();
          |                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                              ^
      234 |  await input(page).press('Control+Shift+M');await tabTo(page,page.getByRole('button',{name:'タブを閉じる',exact:true}));await page.keyboard.press('Enter');await page.keyboard.press('Tab');await page.keyboard.press('Enter');await expect(output(page)).toContainText('KEYBOARD_SECOND');await expect(input(page)).toBeFocused();expect(wire.bytes().length).toBe(before);
      235 | });
      236 |
        at /tmp/soda-native-live-external-omw5fkrr/worktree/web/tests/browser.spec.ts:233:494

    attachment #1: screenshot (image/png) ──────────────────────────────────────────────────────────
    test-results/browser-keyboard-alone-man-75ee3-ort-without-leaking-UI-keys/test-failed-1.png
    ────────────────────────────────────────────────────────────────────────────────────────────────

    Error Context: test-results/browser-keyboard-alone-man-75ee3-ort-without-leaking-UI-keys/error-context.md


(node:2888394) Warning: The 'NO_COLOR' env is ignored due to the 'FORCE_COLOR' env being set.
(Use `node --trace-warnings ...` to show where the warning was created)


[15/25] tests/browser.spec.ts:237:1 › stale dialog targets and malformed topology replies stay visible without retargeting a pane
[16/25] tests/browser.spec.ts:250:1 › a failed late reply keeps a different tab focus and never resends an accepted add
[17/25] tests/browser.spec.ts:259:1 › closing a tab rechecks a changed confirmation set before sending any close
[18/25] tests/browser.spec.ts:270:1 › the server rejects an unseen changed close set before any pane exits and the UI asks again
[19/25] tests/browser.spec.ts:284:1 › a delayed native close event cannot clear a newly reopened confirmation
[20/25] tests/browser.spec.ts:292:1 › nested panes retain their own output, splitter preview cancels, and zoom restores running panes
[21/25] tests/browser.spec.ts:334:1 › real 9, 32 and 64 panes render individually and a slow tail retires before 63 paced unsubscriptions
[22/25] tests/browser.spec.ts:383:1 › a delayed pane status and first paint preserve a newer keyboard focus on an inactive tab
[23/25] tests/browser.spec.ts:396:1 › a hidden status HTTP read aborts before it can block another panes in-flight unsubscribe
[24/25] tests/browser.spec.ts:418:1 › pane mouse and paste ownership survives remote focus, remote zoom and narrow keyboard selection
[25/25] tests/browser.spec.ts:442:1 › a delayed zoom reply keeps a later keyboard focus on an inactive tab
  1 failed
    tests/browser.spec.ts:223:1 › keyboard alone manages tabs and panes in a narrow viewport without leaking UI keys 
  24 passed (2.1m)
smoke: fail (exit 1, 17 本)

```

## coding再開後のR2修正検証
selected削除時の一瞬の空viewがsurvivorをdrainしていたため、itemsの選択修復までview配信を待つ。新caseはsurvivor textareaの同じnode、不要unsubscribe不在、新しい実出力で確認。guardのみ外す負対照とsource/assets exact復元後のpositive2件を確認した。

```text
$ pnpm --dir web test:browser --grep 'closing the selected pane'
$ playwright test --grep 'closing the selected pane'

Running 1 test using 1 worker

(node:2903715) Warning: The 'NO_COLOR' env is ignored due to the 'FORCE_COLOR' env being set.
(Use `node --trace-warnings ...` to show where the warning was created)


[1/1] tests/browser.spec.ts:454:1 › closing the selected pane retains the surviving terminal widget and its input ownership
  1) tests/browser.spec.ts:454:1 › closing the selected pane retains the surviving terminal widget and its input ownership 

    Error: expect(locator).toBeFocused() failed

    Locator:  locator('.pane-surface[data-active=true]').getByLabel('端末への入力', { exact: true })
    Expected: focused
    Received: inactive
    Timeout:  8000ms

    Call log:
      - Expect "toBeFocused" locator('.pane-surface[data-active=true]').getByLabel('端末への入力', { exact: true }) with timeout 8000ms
      - waiting for locator('.pane-surface[data-active=true]').getByLabel('端末への入力', { exact: true })
        17 × locator resolved to <textarea tabindex="0" autocorrect="off" spellcheck="false" aria-label="端末への入力" autocapitalize="off" aria-multiline="false" class="xterm-helper-textarea"></textarea>
           - unexpected value "inactive"


      457 |  await page.getByRole('button',{name:'下に分割',exact:true}).click();await page.getByRole('button',{name:'作成して起動'}).click();await expect(input(page)).toBeFocused();const closing=(await activePane(page).getAttribute('data-pane-id'))!;
      458 |  await page.setViewportSize({width:390,height:728});await input(page).press('Control+Shift+M');await tabTo(page,page.getByRole('button',{name:'ペインを閉じる',exact:true}));await page.keyboard.press('Enter');await page.keyboard.press('Escape');await page.keyboard.press('Enter');await page.keyboard.press('Tab');
    > 459 |  const before=wire.sent.length;await page.keyboard.press('Enter');await expect(page.getByRole('dialog')).not.toBeVisible();await expect(activePane(page)).toHaveAttribute('data-pane-id',survivor);await expect(input(page)).toBeFocused();
          |                                                                                                                                                                                                                              ^
      460 |  await command(page,"printf 'SURVIVOR_''STILL_OWNED\\n'",'SURVIVOR_STILL_OWNED');
      461 |  expect(await widget!.evaluate(element=>element.isConnected)).toBe(true);
      462 |  const unsubscribed=wire.sent.slice(before).filter(frame=>frame.method==='pane_unsubscribe').map(frame=>(frame.params as {pane_id:string}).pane_id);
        at /workspaces/sodashiitsu-rust/web/tests/browser.spec.ts:459:222

    attachment #1: screenshot (image/png) ──────────────────────────────────────────────────────────
    test-results/browser-closing-the-select-df428-get-and-its-input-ownership/test-failed-1.png
    ────────────────────────────────────────────────────────────────────────────────────────────────

    Error Context: test-results/browser-closing-the-select-df428-get-and-its-input-ownership/error-context.md


  1 failed
    tests/browser.spec.ts:454:1 › closing the selected pane retains the surviving terminal widget and its input ownership 
[ELIFECYCLE] Command failed with exit code 1.

```

```text
$ pnpm --dir web test:browser --grep 'closing the selected pane|keyboard alone manages'
$ playwright test --grep 'closing the selected pane|keyboard alone manages'

Running 2 tests using 1 worker

(node:2905164) Warning: The 'NO_COLOR' env is ignored due to the 'FORCE_COLOR' env being set.
(Use `node --trace-warnings ...` to show where the warning was created)


[1/2] tests/browser.spec.ts:223:1 › keyboard alone manages tabs and panes in a narrow viewport without leaking UI keys
[2/2] tests/browser.spec.ts:454:1 › closing the selected pane retains the surviving terminal widget and its input ownership
  2 passed (14.9s)

```

## fresh final R1修正の検証
受理済みresizeの失敗を、hidden/新runでも元pane/run付きで通知する。owner世代guardだけを戻しunit2件と、Vue/Rust実buildした実HTTP/browser通知の試験が失敗。source/assets exact復元後、frontend93件と追加browser1件が成功。最終182 uniqueのcurrent browser27は外部smokeで再確認する。

```text
$ pnpm --dir web exec vitest run tests/resize.test.ts -t 'reports the original accepted resize failure'

 RUN  v5.0.1 /workspaces/sodashiitsu-rust/web

 ❯ tests/resize.test.ts (5 tests | 2 failed | 3 skipped) 8ms
   × reports the original accepted resize failure after its owner becomes hidden 6ms
   × reports the original accepted resize failure after its owner becomes new-run 1ms

⎯⎯⎯⎯⎯⎯⎯ Failed Tests 2 ⎯⎯⎯⎯⎯⎯⎯

 FAIL  tests/resize.test.ts > reports the original accepted resize failure after its owner becomes hidden
 FAIL  tests/resize.test.ts > reports the original accepted resize failure after its owner becomes new-run
AssertionError: expected [] to deeply equal [ { …(3) } ]

- Expected
+ Received

- [
-   {
-     "error": Error {
-       "message": "outcome_unknown",
-     },
-     "pane": "11111111-1111-4111-8111-111111111111",
-     "run": "22222222-2222-4222-8222-222222222222",
-   },
- ]
+ []

 ❯ tests/resize.test.ts:37:55
     35|  scheduler.view(new Map([[P,R]]));scheduler.resize(P,R,10,2,100,20);sc…
     36|  scheduler.view(change==='hidden'?new Map():new Map([[P,W]]));if(chang…
     37|  sent[0]!.reject(failure);await tick();expect(errors).toEqual([{error:…
       |                                                       ^
     38|  if(change==='hidden')expect(sent).toHaveLength(1);else{expect(sent).t…
     39|  scheduler.dispose();

⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯[1/2]⎯


 Test Files  1 failed (1)
      Tests  2 failed | 3 skipped (5)
   Start at  02:04:53
   Duration  211ms (transform 62%, import 22%, worker 8%, tests 8%, environment 1%)


```

```text
$ pnpm --dir web test:browser --grep 'an accepted resize reports'
$ playwright test --grep 'an accepted resize reports'

Running 1 test using 1 worker

(node:2945331) Warning: The 'NO_COLOR' env is ignored due to the 'FORCE_COLOR' env being set.
(Use `node --trace-warnings ...` to show where the warning was created)


[1/1] tests/browser.spec.ts:466:1 › an accepted resize reports its original pane and run after switching tabs
  1) tests/browser.spec.ts:466:1 › an accepted resize reports its original pane and run after switching tabs 

    Error: expect(locator).toContainText(expected) failed

    Locator: getByRole('alert')
    Expected substring: "端末 b8806340（実行 15e9ec6b）"
    Timeout: 8000ms
    Error: element(s) not found

    Call log:
      - Expect "toContainText" getByRole('alert') with timeout 8000ms
      - waiting for getByRole('alert')


      474 |  try{
      475 |   await page.locator(`#tab-${other.id}`).click();await expect(activePane(page)).toHaveAttribute('data-pane-id',otherPane);await expect(activePane(page).locator('.terminal-host')).toHaveAttribute('aria-busy','false');release();
    > 476 |   const alert=page.getByRole('alert');await expect(alert).toContainText(`端末 ${oldPane.slice(0,8)}（実行 ${run.slice(0,8)}）`);await expect(alert).toContainText('操作結果を確認できませんでした');await expect(activePane(page)).toHaveAttribute('data-pane-id',otherPane);
          |                                                           ^
      477 |   await input(page).click();await command(page,"printf 'NEW_''PANE_OK\\n'",'NEW_PANE_OK');expect(requests).toBe(1);
      478 |  }finally{release();}
      479 | });
        at /workspaces/sodashiitsu-rust/web/tests/browser.spec.ts:476:59

    attachment #1: screenshot (image/png) ──────────────────────────────────────────────────────────
    test-results/browser-an-accepted-resize-ea519-nd-run-after-switching-tabs/test-failed-1.png
    ────────────────────────────────────────────────────────────────────────────────────────────────

    Error Context: test-results/browser-an-accepted-resize-ea519-nd-run-after-switching-tabs/error-context.md


  1 failed
    tests/browser.spec.ts:466:1 › an accepted resize reports its original pane and run after switching tabs 
[ELIFECYCLE] Command failed with exit code 1.

```
