# 親統合テスト結果: extension display

## 実行したもの
- 4子producer/consumerの単独証拠は各test-result.md。親は実Rust/Node SDK→current run/grant→native server/raw本文/frame.ready→served Vue→opaque作者を通す新3E2Eを既存全browserと一緒に実行した。
- 最終browser100 passed / 0 failed / 0 skipped。新SDK3件はこの100件の内数であり103件と数えない。Rust/Nodeの静的counter/可視な拒否、二条件、u64maxのBigInt、実作者入力、他面更新でrealm維持、再接続、解除/再許可で復活無し、新set/閉鎖、前後PTY/狭幅を確認。
- 初回の恒久22smokeは16入口成功後にbrowser98pass/2fail。04T10で共通Clientのdisplay応答待ちとPTY回収の結線を修正し、単独4回帰/全260unit/実2回帰/独立点検・修正再reviewを通した。
- 新committed外部製品a65dff3・独立targetでweb以後6入口を再実行しすべて成功。不変更Rust/Cargo/smoke sourceはgit diffが空であり、既成功16入口を再利用。理由なく全22を二重実行しない。coverageはintegration-smoke-coverage.json。22入口全体GO、current config SHA/bytes完全復元、external tracked clean。
- Rust SDK/Node SDK/CLI/package/core/runtimeの既存suiteは起動確認の別証拠とし、親passedへ重複加算しない。display runtime58 passed（51 filtered、skipではない）。fake NDJSON example2件はSDK契約でありactual grants描画の代替としない。

## 受け入れ基準ごとの判定
- AC1: pass — 実Rust/Nodeの作成/更新/送信/閉鎖/機能広告を新3E2Eで結合確認。format/title/size/TTL/listの境界は01core/02runtimeの単独実契約と恒久display smoke。
- AC2: pass — 01のAuthority/owner guard、02の実Hub publication/current grant/subscription/raw response dropの別scope/root/run拒否証拠を参照。04はconnection/epochを現在grantへ直接接続し、親は実SDKと実screenで正常結線を確認。
- AC3: pass — actual二条件/既定false/保存/解除と非復活、専用CSP/opaque frame/port/unsafe static入力を実browserで確認。通常再起動/競合保存/owned IOは02の実FD試験を参照。
- AC4: pass — served Vue100でowner/表示/開閉/操作/data/再接続と既存IME/PTY/複数paneを確認。親で見つかったslow receiverの回収阻害も同じ全体実行で修正後pass。
- AC5: pass — TTL/run/pane/scope/政策変更・late handler/IO/caller取消と実cleanup/journalは01/02の実試験、04のfinite read/no replayとfocus世代、親のpolicy解除/新set/実runにより確認。
- AC6: pass — core/model/mailbox/ACK/read permit/操作32/送信80ms/encoded byte・nodeの境界と負対照、実slow consumer/切断/actual body dropを子証拠・全smokeで確認。ログへ本文/題/dataを出さない。OS heap/CPUの硬いsandboxとはしない。
- AC7: test部分pass — 各子のpure/実IO/DOM/負対照/committed外部smoke/重要taskcheck/cross/final、親実結合100/全22入口/親cross0。親のfresh finalは次のreview工程で必須として残る。
- AC8: 手順更新pass — docs/display.md/SDK例/READMEとnative progressを更新。残artifact/app/task/desktop routing、上位T7以降・他OS/正式性能の未完了を保持し、このleaf後も自律継続する。
- AC-I1: pass — actual set/close/解除/再許可と新setだけの復活、local disclosure（同id版更新保持）/設定開閉を確認。
- AC-I2: pass — current確認/CAS/取消/epoch変更、受理済known ID保持/read-only累計上限/不明effectを02/04と実policy E2Eで確認。
- AC-I3: pass — 固定frameのnative formとparent head/設定/開閉をkeyboard、trusted EscapeとTab trapで確認。
- AC-I4: pass — actual DOM focus/engage/3回cooldown、版・phase・visible・blockedのlate callback、dialog生存openerを確認。
- AC-I5: pass — actual served VueでPTY前後と面/設定内のno input leak、既存IME/paste/複数pane/遅延tail/hidden statusとmobileを確認。

## 失敗の証跡
実行コマンド: `python3 /tmp/soda-display-parent-external.py` → `./scripts/aidev smoke` → 外部 `./scripts/smoke --web`。raw出力:

```text
  1) tests/browser.spec.ts:302:1 › real 9, 32 and 64 panes render individually and a slow tail retires before 63 paced unsubscriptions 

    Error: expect(received).toBeGreaterThan(expected)

    Expected: > 1
    Received:   1

    Call Log:
    - Timeout 8000ms exceeded while waiting on the predicate

      340 |  await expect.poll(()=>holding).toBe(true);await expect.poll(()=>wire.received.some(frame=>frame.event==='terminal_begin'&&frame.pane_id===tail.id&&frame.sequence===heldSequence)).toBe(true);
      341 |  const before=wire.sent.filter(frame=>frame.method==='pane_unsubscribe').length;
    > 342 |  await otherTab.click();await expect.poll(()=>wire.sent.filter(frame=>frame.method==='pane_unsubscribe').length).toBeGreaterThan(before);
          |                                                                                                                  ^
      343 |  expect((wire.sent.filter(frame=>frame.method==='pane_unsubscribe')[before]!.params as {pane_id:string}).pane_id).toBe(tail.id);
      344 |  release();
      345 |  await expect(output(page)).toContainText('PANE_64_READY',{timeout:15000});await expect(page.locator('.pane-surface')).toHaveCount(1);await expect(page.getByRole('status')).toHaveText('接続済み');
        at /tmp/soda-native-live-external-omw5fkrr/worktree/web/tests/browser.spec.ts:342:114

    attachment #1: screenshot (image/png) ──────────────────────────────────────────────────────────
    test-results/browser-real-9-32-and-64-p-2e822-re-63-paced-unsubscriptions/test-failed-1.png
    ────────────────────────────────────────────────────────────────────────────────────────────────

    Error Context: test-results/browser-real-9-32-and-64-p-2e822-re-63-paced-unsubscriptions/error-context.md


(node:3142235) Warning: The 'NO_COLOR' env is ignored due to the 'FORCE_COLOR' env being set.
(Use `node --trace-warnings ...` to show where the warning was created)


[22/100] tests/browser.spec.ts:351:1 › a delayed pane status and first paint preserve a newer keyboard focus on an inactive tab
[23/100] tests/browser.spec.ts:364:1 › a hidden status HTTP read aborts before it can block another panes in-flight unsubscribe
  2) tests/browser.spec.ts:364:1 › a hidden status HTTP read aborts before it can block another panes in-flight unsubscribe 

    Error: expect(received).toBeGreaterThan(expected)

    Expected: > 0
    Received:   0

    Call Log:
    - Timeout 8000ms exceeded while waiting on the predicate

      377 |  const count=wire.sent.filter(frame=>frame.method==='pane_unsubscribe').length,welcomes=wire.received.filter(frame=>frame.event==='welcome').length;
      378 |  try{
    > 379 |   await otherTab.click();await expect.poll(()=>aborted).toBe(true);await expect.poll(()=>wire.sent.filter(frame=>frame.method==='pane_unsubscribe').length).toBeGreaterThan(count);
          |                                                                                                                                                             ^
      380 |   expect((wire.sent.filter(frame=>frame.method==='pane_unsubscribe')[count]!.params as {pane_id:string}).pane_id).toBe(pane);releaseWS();
      381 |   await expect(activePane(page)).toHaveAttribute('data-pane-id',other.pane_id);await expect(activePane(page).locator('.terminal-host')).toHaveAttribute('aria-busy','false');
      382 |   expect(wire.received.filter(frame=>frame.event==='welcome')).toHaveLength(welcomes);await input(page).click();await command(page,"printf 'UNBLOCKED_OTHER\\n'",'UNBLOCKED_OTHER');
        at /tmp/soda-native-live-external-omw5fkrr/worktree/web/tests/browser.spec.ts:379:157

    attachment #1: screenshot (image/png) ──────────────────────────────────────────────────────────
    test-results/browser-a-hidden-status-HT-f5b55-panes-in-flight-unsubscribe/test-failed-1.png
    ────────────────────────────────────────────────────────────────────────────────────────────────

    Error Context: test-results/browser-a-hidden-status-HT-f5b55-panes-in-flight-unsubscribe/error-context.md


(node:3142800) Warning: The 'NO_COLOR' env is ignored due to the 'FORCE_COLOR' env being set.
(Use `node --trace-warnings ...` to show where the warning was created)


```


初回全browserの終端raw:
```text
  2 failed
    tests/browser.spec.ts:302:1 › real 9, 32 and 64 panes render individually and a slow tail retires before 63 paced unsubscriptions 
    tests/browser.spec.ts:364:1 › a hidden status HTTP read aborts before it can block another panes in-flight unsubscribe 
  98 passed (6.2m)
smoke: fail (exit 1, 22 本)
```
原因・修正・4回帰beforefix/negativeとexact復元は04-ui D11/T10のraw、正式parent test sent_backと子の逆順unapprove/coding再開はstate/metricsに保存。修正後全100成功を下記rawで確認した。

## 起動確認（smoke）
初回全文はexternal-full-smoke.log（16成功後の失敗も保持）。修正後の実コマンドと全raw:

```text
smoke: 20261116-native-extension-display
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && ./scripts/smoke --web

Running 100 tests using 1 worker

(node:3181607) Warning: The 'NO_COLOR' env is ignored due to the 'FORCE_COLOR' env being set.
(Use `node --trace-warnings ...` to show where the warning was created)


[1/100] tests/browser.spec.ts:8:1 › login, cancel, shell, native Unicode/IME/clipboard, focus and narrow geometry
[2/100] tests/browser.spec.ts:34:1 › stop/cancel/new run/delete and normal restart keep UUIDs without adopting a process
[3/100] tests/browser.spec.ts:46:1 › network reconnect gets a new connection and never replays an old input batch
[4/100] tests/browser.spec.ts:55:1 › malformed current frames stop input until explicit reconnect; logout revokes the other tab
[5/100] tests/browser.spec.ts:64:1 › failed start and oversized paste are visible failures without an implicit fallback
[6/100] tests/browser.spec.ts:71:1 › actual VT history, attributes, alternate screen and enhanced input reach the same raw process
[7/100] tests/browser.spec.ts:110:1 › repeated subscription failures stop automatic reconnect after six attempts
[8/100] tests/browser.spec.ts:117:1 › keyboard alone reaches dialogs, pane selection, history and copy after process exit
[9/100] tests/browser.spec.ts:127:1 › a pending first commit keeps select-all disabled and never focuses an unpainted terminal
[10/100] tests/browser.spec.ts:136:1 › malformed native wide-cell layout closes without rendering or ACK
[11/100] tests/browser.spec.ts:145:1 › workspace tabs add, split, name, reorder and close real panes
[12/100] tests/browser.spec.ts:167:1 › a delayed created pane deleted by another client never leaves the browser on a missing selection
[13/100] tests/browser.spec.ts:180:1 › a delayed add result preserves a manually focused inactive tab after closing the pending dialog
[14/100] tests/browser.spec.ts:191:1 › keyboard alone manages tabs and panes in a narrow viewport without leaking UI keys
[15/100] tests/browser.spec.ts:205:1 › stale dialog targets and malformed topology replies stay visible without retargeting a pane
[16/100] tests/browser.spec.ts:218:1 › a failed late reply keeps a different tab focus and never resends an accepted add
[17/100] tests/browser.spec.ts:227:1 › closing a tab rechecks a changed confirmation set before sending any close
[18/100] tests/browser.spec.ts:238:1 › the server rejects an unseen changed close set before any pane exits and the UI asks again
[19/100] tests/browser.spec.ts:252:1 › a delayed native close event cannot clear a newly reopened confirmation
[20/100] tests/browser.spec.ts:260:1 › nested panes retain their own output, splitter preview cancels, and zoom restores running panes
[21/100] tests/browser.spec.ts:302:1 › real 9, 32 and 64 panes render individually and a slow tail retires before 63 paced unsubscriptions
[22/100] tests/browser.spec.ts:351:1 › a delayed pane status and first paint preserve a newer keyboard focus on an inactive tab
[23/100] tests/browser.spec.ts:364:1 › a hidden status HTTP read aborts before it can block another panes in-flight unsubscribe
[24/100] tests/browser.spec.ts:386:1 › pane mouse and paste ownership survives remote focus, remote zoom and narrow keyboard selection
[25/100] tests/browser.spec.ts:410:1 › a delayed zoom reply keeps a later keyboard focus on an inactive tab
[26/100] tests/browser.spec.ts:422:1 › closing the selected pane retains the surviving terminal widget and its input ownership
[27/100] tests/browser.spec.ts:434:1 › an accepted resize reports its original pane and run after switching tabs
[28/100] tests/display-browser.spec.ts:25:44 › actual Rust SDK drives current static/script Vue, exact integers, reconnect, policy and closure
[29/100] tests/display-browser.spec.ts:25:44 › actual Node SDK drives current static/script Vue, exact integers, reconnect, policy and closure
[30/100] tests/display-browser.spec.ts:48:1 › global script policy never substitutes for the actual extension allow
[31/100] tests/display-frame.spec.ts:52:1 › fixed public pages have distinct CSP/sandbox/permissions and no external script bridge entry
[32/100] tests/display-frame.spec.ts:71:1 › actual static opaque frame binds blank once, renders sanitized Markdown, and submits trusted string fields
[33/100] tests/display-frame.spec.ts:86:1 › parent rejects real opaque wrong-window/wrong-nonce/wrong-protocol bootstrap before accepting one current port
[34/100] tests/display-frame.spec.ts:110:1 › actual script frame preserves 64bit data, blocks parent/auth networking/eval, and ignores public-window action forgeries
[35/100] tests/display-frame.spec.ts:126:1 › static form is reachable from the parent head with Tab and submits with Enter
[36/100] tests/display-frame.spec.ts:139:1 › actual trusted Escape is captured before author code and returns focus to the live parent head
[37/100] tests/display-frame.spec.ts:147:1 › second iframe load closes the current realm and rejects old renderer/data observations
[38/100] tests/display-frame.spec.ts:156:1 › queued old port actions are discarded on close and cannot affect a replacement frame
[39/100] tests/display-frame.spec.ts:165:1 › static excessive DOM reports only fixed render_failed and removes the frame
[40/100] tests/display-frame.spec.ts:171:1 › visible frame ping has one pending ID, exact pong progress, and cleanup on close
[41/100] tests/display-frame.spec.ts:181:1 › visible unanswered ping closes after the real deadline while hidden host keeps no pending ping
[42/100] tests/display-ui.spec.ts:23:1 › static panel and band preserve the terminal widget and focus through metadata and body changes
[43/100] tests/display-ui.spec.ts:37:1 › native disclosure closes the frame and reopening reads the current body without optimistic dismiss
[44/100] tests/display-ui.spec.ts:51:1 › static form Tab and Enter produce one current action and blocked frames accept no interaction
[45/100] tests/display-ui.spec.ts:61:1 › local body errors offer a read-only retry and narrow panes keep terminal and heads reachable
[46/100] tests/display-ui.spec.ts:72:1 › minimum-height pane keeps the terminal inside its actual available content height
[47/100] tests/display-ui.spec.ts:78:1 › narrow terminal without display panels uses the full available pane height
[48/100] tests/display-ui.spec.ts:84:1 › script interaction starts only after a trusted parent gesture and Escape restores the live head
[49/100] tests/display-ui.spec.ts:94:1 › actual unauthorized DOM focus is restored and three attempts close the pane script until cooldown
[50/100] tests/display-ui.spec.ts:109:1 › leaving or blocking script engagement and controlled visibility invalidation never restore stale focus
[51/100] tests/display-ui.spec.ts:124:1 › offscreen script frames cannot engage and scrolling away ends the current engagement
[52/100] tests/display-ui.spec.ts:131:1 › a child window focus attempt returns to the live static frame that previously held keyboard focus
[53/100] tests/display-ui.spec.ts:147:1 › display settings require confirmation, support keyboard cancellation, and return to the live opener
[54/100] tests/display-ui.spec.ts:154:1 › accepted settings keep the same operation ID when closed before the response and are never resent on reopening
[55/100] tests/display-ui.spec.ts:160:1 › a lost settings response is observed by its known ID without resending the mutation
[56/100] tests/display-ui.spec.ts:165:1 › actual saved preference and incomplete cleanup remain visible together for an uncertain settings result
[57/100] tests/display-ui.spec.ts:170:1 › late settings reads cannot overwrite a newer dialog lifetime
[58/100] tests/display-ui.spec.ts:175:1 › a connection change invalidates unsubmitted settings confirmation and requires a fresh current read
[59/100] tests/display-ui.spec.ts:181:1 › settings trap real keyboard focus and stop controlled paste and wheel events at the dialog boundary
[60/100] tests/display-ui.spec.ts:188:1 › completed display actions remain observable after their face disappears without claiming handler completion
[61/100] tests/display-ui.spec.ts:193:1 › settings automatic observation stops at thirty total reads across closing and reopening then permits only manual reads
[62/100] tests/display-ui.spec.ts:200:1 › disabling script settings confirms closure and submits the explicitly chosen false value
[63/100] tests/display-ui.spec.ts:204:1 › a changed actual generation rejects an old settings confirmation before accepting an intent
[64/100] tests/display-ui.spec.ts:208:45 › settings rejected effects do not label recorded preferences as saved
[65/100] tests/display-ui.spec.ts:208:45 › settings unknown effects do not label recorded preferences as saved
[66/100] tests/display-ui.spec.ts:215:1 › served header actions remain reachable at intermediate widths after adding display settings
[67/100] tests/display-ui.spec.ts:226:1 › an actual generation change before confirmation returns focus to the live dialog heading
[68/100] tests/display-ui.spec.ts:230:1 › policy result waiter observes the new operation among identical older saved preferences
[69/100] tests/display-ui.spec.ts:237:1 › author updates retain local disclosure and fetch the latest body only when explicitly opened
[70/100] tests/extensions-browser.spec.ts:15:1 › actual Rust and Node peers expose full current registration, logs and explicit saved controls
[71/100] tests/extensions-browser.spec.ts:31:1 › project decisions confirm the actual root and complete JSON, and enabling does not approve it
[72/100] tests/extensions-browser.spec.ts:43:1 › modal traps keyboard, stops observations on close and stays within a 390px viewport
[73/100] tests/extensions-browser.spec.ts:59:1 › an accepted change survives close and reopen without replay or a late focus steal
[74/100] tests/extensions-browser.spec.ts:69:1 › closing an unsubmitted confirmation discards it while retaining no change request
[75/100] tests/extensions-browser.spec.ts:77:1 › returning from details restores the same registration button
[76/100] tests/extensions-browser.spec.ts:82:1 › periodic observation does not repeatedly fetch full registration JSON
[77/100] tests/extensions-browser.spec.ts:89:1 › a changed digest invalidates confirmation and removal falls back to the manager heading
[78/100] tests/extensions-browser.spec.ts:100:1 › a renewed real connection reads a known accepted result after a lost HTTP reply without replay
[79/100] tests/extensions-browser.spec.ts:115:1 › closing a pending registration read aborts it and ignores the late reply after reopen
[80/100] tests/extensions-browser.spec.ts:124:1 › session revocation clears private candidates and operation results from the UI
[81/100] tests/extensions-browser.spec.ts:133:1 › dismissing a completed result retains a keyboard focus inside the modal
[82/100] tests/extensions-browser.spec.ts:139:1 › keyboard alone selects, reads logs, cancels, confirms and returns without leaking PTY input
[83/100] tests/registrations-browser.spec.ts:18:1 › current managed metadata survives actual screen read confirmation and save
[84/100] tests/registrations-browser.spec.ts:31:1 › actual Rust and Node registrations save through the UI, preserve complete fields and order, remove and restart
[85/100] tests/registrations-browser.spec.ts:49:1 › project registration shows the resolved destination and still needs separate approval
[86/100] tests/registrations-browser.spec.ts:61:1 › manual source changes conflict without overwrite or replay and retain the submitted input for copying
[87/100] tests/registrations-browser.spec.ts:70:1 › duplicate keys reach native validation unchanged and a malformed source is never repaired by the UI
[88/100] tests/registrations-browser.spec.ts:78:1 › an accepted edit survives close, reopen and lost reply with only known-ID reads and no late focus steal
[89/100] tests/registrations-browser.spec.ts:85:1 › keyboard cancellation, narrow layout and text input stay inside the editor without PTY keys
[90/100] tests/registrations-browser.spec.ts:95:1 › connection renewal keeps a copyable draft but invalidates its old source and never rebinds a new version
[91/100] tests/registrations-browser.spec.ts:106:1 › a closed pending source read is aborted and cannot overwrite a later draft or steal focus
[92/100] tests/registrations-browser.spec.ts:114:1 › automatic result reads stop cumulatively at thirty across reopening and manual reads never restart them
[93/100] tests/registrations-browser.spec.ts:127:1 › session revocation removes private draft and retained registration outcomes before a new login
[94/100] tests/registrations-browser.spec.ts:134:1 › acknowledging a result or discarding a draft leaves keyboard focus inside the editor
[95/100] tests/registrations-browser.spec.ts:140:1 › a manual result read keeps focus inside while its button is disabled and the reply is delayed
[96/100] tests/registrations-browser.spec.ts:147:1 › connection loss during confirmation returns to a disabled copyable draft with focus still inside
[97/100] tests/registrations-browser.spec.ts:155:1 › changing the destination discards an unsubmitted confirmation and read never creates the missing project folder
[98/100] tests/registrations-browser.spec.ts:162:1 › saving identical current content reports no change and preserves original file bytes and permissions
[99/100] tests/registrations-browser.spec.ts:167:1 › a full 64KiB current document crosses the read envelope intact and every entry remains editable
[100/100] tests/registrations-browser.spec.ts:173:1 › one full document-sized entry remains editable when pretty printing would exceed the raw input limit
  100 passed (6.0m)
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && ./scripts/smoke --topology

running 4 tests
....
test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 1.00s

$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && ./scripts/smoke --sdk

running 7 tests
.......
test result: ok. 7 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s


running 6 tests
......
test result: ok. 6 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.02s


running 4 tests
....
test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s


running 13 tests
.............
test result: ok. 13 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.15s


running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

sdk: current NDJSON, explicit close with open stdin, actual process exit and permanent stdio claim passed

running 2 tests
..
test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 8.18s

$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && ./scripts/smoke --node-sdk
✔ standard values preserve Unicode, keys, i64/u64 and finite float bits (3.454151ms)
✔ duplicate decoded keys, nonstandard scalars, encoding and syntax fail without payload diagnostics (2.099358ms)
✔ outbound input rejects non-JSON values and never invokes getters, toJSON or proxy traps (20.172137ms)
✔ depth and node budgets stop before parsing invalid large tails (150.401713ms)
✔ directional exact byte budgets stay separate (355.817227ms)
✔ current hello is strict immutable metadata with user and project scope (3.853234ms)
✔ requests use fresh SDK UUIDs and replies preserve absent and explicit null (2.967254ms)
✔ current event shapes reject malformed data instead of treating it as a reply (0.670264ms)
✔ framing keeps split Unicode/CRLF bytes, blank rules and poison on partial EOF (1.647466ms)
✔ framing accepts its exact line limit and releases storage on overrun (59.703735ms)
✔ current closed preserves targets and accepts only native reasons (19.930138ms)
✔ current action preserves target operation and optional string data (1.724532ms)
✔ missing legacy alias unknown fields and bad target IDs fail (2.316396ms)
✔ display names actions times and string data have current bounds (58.907676ms)
✔ actual native parser and reply producer preserve Node values and SDK correlation IDs (24.249954ms)
✔ native host accepts the exact four-MiB request and produces an eight-MiB-minus-one reply (398.166382ms)
✔ a small hello arrives without filling 8192 bytes or ending the stream (12.082567ms)
✔ concurrent calls correlate reverse replies and distinguish absent, null and business errors (4.845986ms)
✔ queued Abort resists stopImmediatePropagation and removes only its own listener (1.894962ms)
✔ an admission exception settles the original promise without an orphan rejection or write (1.464782ms)
✔ sent Abort keeps eight tombstones, and a late reply frees only its own slot (3.964493ms)
✔ a blocked write leaves read and deadlines live and never emits expired or cancelled queued lines (104.888143ms)
✔ outgoing bytes include the blocked active writer while admission slots remain available (295.516979ms)
✔ a result arriving before the write callback never releases active bytes or replays the request (171.483864ms)
✔ normal EOF drains coalesced pane events then wakes an empty pending consumer (5.527597ms)
✔ required event overflow preserves existing data and returns the terminal fault once (2.600783ms)
✔ large pane replacement does not deadlock and required event byte overflow is explicit (214.961457ms)
✔ unknown and duplicate reply IDs are terminal and never complete another request (3.321957ms)
✔ truncated input, unexpected hello and nonadvertised events do not recover silently (2.041017ms)
✔ failed constructor closes owned streams and cleanup removes only SDK listeners (11.297137ms)
✔ shutdown observation timeout retains an unfinished write owner until its actual callback (5016.328031ms)
✔ ordinary stream IO errors become fixed Transport diagnostics and resolve outstanding calls as unknown (3.778013ms)
✔ one owned Duplex closes once and repeated completed calls release Abort subscriptions (2.161595ms)
✔ invalid transport mode or options reject before taking ownership (0.49756ms)
✔ a buffer produced synchronously by read(0) cannot exceed the observed input cap or publish hello first (3.331675ms)
✔ a synchronous producer during an empty-buffer pull cannot dispatch data beyond the observed cap (3.11746ms)
✔ actual process stdio close (79.728823ms)
✔ actual process stdio retry (107.799517ms)
✔ actual process stdio eof (68.62465ms)
✔ actual process stdio slow (5205.64793ms)
✔ actual process stdio broken (88.547199ms)
✔ actual process stdio worker (60.847735ms)
✔ actual process stdio unsupported (36.946956ms)
ℹ tests 43
ℹ suites 0
ℹ pass 43
ℹ fail 0
ℹ cancelled 0
ℹ skipped 0
ℹ todo 0
ℹ duration_ms 5969.059457
node-sdk: current NDJSON, explicit close with open stdin, actual process exit and permanent stdio claim passed

running 2 tests
..
test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 8.38s

$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && ./scripts/smoke --package-format

running 22 tests
......................
test result: ok. 22 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 1.04s


running 9 tests
.........
test result: ok. 9 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.10s


running 8 tests
........
test result: ok. 8 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s


running 13 tests
.............
test result: ok. 13 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.07s


running 7 tests
.......
test result: ok. 7 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s


running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s


running 5 tests
.....
test result: ok. 5 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s


running 4 tests
....
test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.08s


running 3 tests
...
test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.02s


running 6 tests
......
test result: ok. 6 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.04s


running 11 tests
...........
test result: ok. 11 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.24s


running 5 tests
.....
test result: ok. 5 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.03s

native: actual SDK files, independent hashes, disabled install/update, explicit enable/disable/remove with retained data in both scopes passed
javascript: actual SDK files, independent hashes, disabled install/update, explicit enable/disable/remove with retained data in both scopes passed
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && ./scripts/smoke --display

running 4 tests
....
test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s


running 6 tests
......
test result: ok. 6 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s


running 11 tests
...........
test result: ok. 11 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.02s


running 12 tests
............
test result: ok. 12 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s


running 1 test
.
test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s


running 2 tests
..
test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.04s

all doctests ran in 1.16s; merged doctests compilation took 1.11s

running 58 tests
..........................................................
test result: ok. 58 passed; 0 failed; 0 ignored; 0 measured; 51 filtered out; finished in 21.50s

display example rust: actual stdio/SDK calls, current target, action/send/close passed (fake peer)
display example node: actual stdio/SDK calls, current target, action/send/close passed (fake peer)
smoke: pass (exit 0, 6 本)
```

## 未検証の穴（skip / 環境不足）
- 今回のbrowser100はskip0。filteredの51server library testは選択対象外であり、合格/skipへ加算しない。
- Windows/macOS・実LAN・正式PSS/CPU/latency・配布/通常更新・CLI/TUI表示・高度配置・残artifact/app/task/desktop routingと残native機能は上位workに未完了として保持。
- 任意scriptのhard CPU/heap隔離と全navigationの通信前遮断を保証しない。親のfresh finalはこのtestの後に実施する。

## review後の受入
親fresh final R1は指摘0件。AC7の最終独立点検まで完了し、AC8の進捗/残機能を更新してlocal deliverへ進む。検証結果は100browser/全22入口のまま、再実行数を加算しない。
