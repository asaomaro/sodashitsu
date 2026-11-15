# テスト結果: Webタブ・ペイン操作

## 実行したもの
- `pnpm --dir web test`: 72 passed / 0 failed / 0 skipped（research/final-unit.txt）。
- `SODA_SERVER_BIN=.../target/release/soda pnpm --dir web exec playwright test`: 全16 passed / 0 failed / 0 skipped、1.3分（research/final-browser.txt）。単体と合わせ88unique。
- Vue build/typecheckとRust releaseのembedded assets再build成功。全fixtureは実HTTP配信app.jsとcurrent web/distのbytes一致を検査する。
- `cargo check --locked --workspace --all-targets`、`cargo fmt -- --check` 成功（research/final-workspace-check.txt）。Rustの処理本体は変更しておらず、既存backend全testを理由なく重複実行しない。
- `aidev coverage --strict` design/tasks各11/11、gap0。
- T1 taskcheck R1ゼロ、T2 R1 must1→修正R2ゼロ、cross R1ゼロ。T3のform error追加修正もcrossで独立再点検した。

## 受け入れ基準ごとの判定
- AC1: pass。DOM tablist/selected、各実端末のmarker、手動tab確定/背景通知とローカル選択維持を検証。
- AC2: pass。tab追加/右下分割と新端末への実入力、取消で構造不変、存在しないprogramで増加なし。
- AC3: pass。名前/順序DOM、消えたdialog対象への要求0件、malformed success拒否と元ラベル維持。
- AC4: pass。確認内の対象/件数、取消、pane/tab close後の残存PTY出力・focus、最後のworkspaceから空画面へ。
- AC5: pass。単発HTTP、epoch/shape/budget、pending close後のsuccess/503で別focus維持、newpaneが他clientから削除済みの遅いsuccessから残存paneへ修復。各browser要求の回数/DOM/frameを確認。
- AC6: frontend88uniqueと静的検査/crossまで完了。外部committed17smoke、fresh final/local deliverを下記へ追記する。
- AC-I1: pass。button/dialog/Escape/取消、入力破棄/構造不変。
- AC-I2: pass。form確定/取消、reply保留中の「閉じる」とpending継続/結果通知。
- AC-I3: pass。全tab/pane操作をkeyboardだけで通す。Tab/Shift+Tab、左右/Home/End/Enterの手動tab、dialog確定/取消、端末のCtrl+Shift+Mを検証。
- AC-I4: pass。dialog初期/取消opener、初回paint前のfocus禁止、後継focus、reorderとkeyed DOM移動後同一tab focus、async error後のmodal内部focus。
- AC-I5: pass。390pxで横overflowなし、実keyboard UI操作のbytesがPTYへ増えない、既存IME/clipboard/historyの全browser維持。research/mobile-controls.pngをrootが目視確認。

## 失敗の証跡
現test工程ラウンドは失敗なし。coding中の実不具合と試験のレイアウト前提の差異はD5〜D10に記録した。hardcoded履歴40行目とUIからのTab一周は、新しい行高/端末Tab境界に合わせ試験を修正した（t2-browser.txt/t3-browser-initial.txt）。

以下はfix-only revert後にVue/Rustを再buildして実行した生出力。各回は他のbuild/edit/reviewを重ねず、sourceとcompiled assetsを完全復元して再buildした正対照も成功。実際の復元SHAと修正差分patchはresearchの各restoration.json/*-fix.patchを参照。

### close-focus

```text

Running 1 test using 1 worker

(node:2386136) Warning: The 'NO_COLOR' env is ignored due to the 'FORCE_COLOR' env being set.
(Use `node --trace-warnings ...` to show where the warning was created)


[1/1] tests/browser.spec.ts:174:1 › workspace tabs add, split, name, reorder and close real panes
  1) tests/browser.spec.ts:174:1 › workspace tabs add, split, name, reorder and close real panes ───

    Error: expect(locator).toBeFocused() failed

    Locator:  getByLabel('端末への入力', { exact: true })
    Expected: focused
    Received: inactive
    Timeout:  8000ms

    Call log:
      - Expect "toBeFocused" getByLabel('端末への入力', { exact: true }) with timeout 8000ms
      - waiting for getByLabel('端末への入力', { exact: true })
        20 × locator resolved to <textarea tabindex="0" autocorrect="off" spellcheck="false" aria-label="端末への入力" autocapitalize="off" aria-multiline="false" class="xterm-helper-textarea"></textarea>
           - unexpected value "inactive"


      187 |  let releaseClose!:()=>void,closeAccepted!:()=>void;const closeGate=new Promise<void>(resolve=>{releaseClose=resolve;}),accepted=new Promise<void>(resolve=>{closeAccepted=resolve;});
      188 |  await page.route('**/api/v1/workspace-operations',async route=>{if(route.request().postDataJSON().op!=='close_pane'){await route.continue();return;}const response=await route.fetch();closeAccepted();await closeGate;await route.fulfill({response});});
    > 189 |  await page.getByRole('button',{name:'ペインを閉じる',exact:true}).click();await page.getByRole('button',{name:'終了して閉じる',exact:true}).click();await accepted;await expect(page.getByLabel('このタブのペイン（選択して表示）').locator('option')).toHaveCount(1);await expect(page.locator('.terminal-host')).toHaveAttribute('aria-busy','false');releaseClose();await expect(page.getByRole('dialog')).not.toBeVisible();await page.unroute('**/api/v1/workspace-operations');await expect(output(page)).toContainText('SECOND_TAB');await expect(input(page)).toBeFocused();
          |                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                          ^
      190 |  await page.getByRole('tab').last().click();await expect(output(page)).toContainText('ORIGINAL_PANE');await expect(page.getByRole('tab').last()).toBeFocused();
      191 |  await page.getByRole('button',{name:'タブを閉じる',exact:true}).click();await page.getByRole('button',{name:'終了して閉じる',exact:true}).click();await expect(page.getByRole('tab')).toHaveCount(1);await expect(output(page)).toContainText('SECOND_TAB');await expect(input(page)).toBeFocused();
      192 |  expect((await state(page,soda)).snapshot.workspaces[0]!.tabs.some(t=>t.id===first.id)).toBe(false);
        at /workspaces/sodashiitsu-rust/web/tests/browser.spec.ts:189:522

    attachment #1: screenshot (image/png) ──────────────────────────────────────────────────────────
    test-results/browser-workspace-tabs-add-c6a09-eorder-and-close-real-panes/test-failed-1.png
    ────────────────────────────────────────────────────────────────────────────────────────────────

    Error Context: test-results/browser-workspace-tabs-add-c6a09-eorder-and-close-real-panes/error-context.md


  1 failed
    tests/browser.spec.ts:174:1 › workspace tabs add, split, name, reorder and close real panes ────
```

### reorder-owner

```text

Running 1 test using 1 worker

(node:2405088) Warning: The 'NO_COLOR' env is ignored due to the 'FORCE_COLOR' env being set.
(Use `node --trace-warnings ...` to show where the warning was created)


[1/1] tests/browser.spec.ts:174:1 › workspace tabs add, split, name, reorder and close real panes
  1) tests/browser.spec.ts:174:1 › workspace tabs add, split, name, reorder and close real panes ───

    Error: expect(locator).toBeFocused() failed

    Locator:  getByRole('tab', { selected: true })
    Expected: focused
    Received: inactive
    Timeout:  8000ms

    Call log:
      - Expect "toBeFocused" getByRole('tab', { selected: true }) with timeout 8000ms
      - waiting for getByRole('tab', { selected: true })
        20 × locator resolved to <button role="tab" tabindex="0" type="button" aria-selected="true" id="tab-6a213186-440c-42ee-8080-1d0b65856717" aria-controls="panel-6a213186-440c-42ee-8080-1d0b65856717">…</button>
           - unexpected value "inactive"


      180 |  await expect(page.getByRole('tab')).toHaveCount(2);await expect(input(page)).toBeFocused();await command(page,"printf 'SECOND_TAB\\n'",'SECOND_TAB');
      181 |  await page.getByRole('button',{name:'タブ名を変更',exact:true}).click();await expect(page.getByLabel('新しい名前')).toBeFocused();await page.getByLabel('新しい名前').fill('調査タブ');await page.getByRole('button',{name:'名前を保存',exact:true}).click();await expect(page.getByRole('tab',{selected:true})).toContainText('調査タブ');
    > 182 |  await page.getByRole('button',{name:'タブを前へ',exact:true}).click();await expect(page.getByRole('tab').first()).toContainText('調査タブ');await expect(page.getByRole('tab',{selected:true})).toBeFocused();
          |                                                                                                                                                                                         ^
      183 |  await page.getByRole('button',{name:'右に分割',exact:true}).click();await page.getByRole('button',{name:'作成して起動',exact:true}).click();
      184 |  await expect(page.getByLabel('このタブのペイン（選択して表示）').locator('option')).toHaveCount(2);await expect(input(page)).toBeFocused();await command(page,"printf 'RIGHT_PANE\\n'",'RIGHT_PANE');
      185 |  await page.getByRole('button',{name:'ペイン名を変更',exact:true}).click();await page.getByLabel('新しい名前').fill('右の端末');await page.getByRole('button',{name:'名前を保存',exact:true}).click();await expect(page.getByLabel('このタブのペイン（選択して表示）')).toContainText('右の端末');
        at /workspaces/sodashiitsu-rust/web/tests/browser.spec.ts:182:185

    attachment #1: screenshot (image/png) ──────────────────────────────────────────────────────────
    test-results/browser-workspace-tabs-add-c6a09-eorder-and-close-real-panes/test-failed-1.png
    ────────────────────────────────────────────────────────────────────────────────────────────────

    Error Context: test-results/browser-workspace-tabs-add-c6a09-eorder-and-close-real-panes/error-context.md


  1 failed
    tests/browser.spec.ts:174:1 › workspace tabs add, split, name, reorder and close real panes ────
```

### reorder-keyed

```text

Running 1 test using 1 worker

(node:2406750) Warning: The 'NO_COLOR' env is ignored due to the 'FORCE_COLOR' env being set.
(Use `node --trace-warnings ...` to show where the warning was created)


[1/1] tests/browser.spec.ts:174:1 › workspace tabs add, split, name, reorder and close real panes
  1) tests/browser.spec.ts:174:1 › workspace tabs add, split, name, reorder and close real panes ───

    Error: expect(locator).toBeFocused() failed

    Locator:  getByRole('tab', { selected: true })
    Expected: focused
    Received: inactive
    Timeout:  8000ms

    Call log:
      - Expect "toBeFocused" getByRole('tab', { selected: true }) with timeout 8000ms
      - waiting for getByRole('tab', { selected: true })
        20 × locator resolved to <button role="tab" tabindex="0" type="button" aria-selected="true" id="tab-f7b151d4-3de2-44bb-b5c2-0849a21f9866" aria-controls="panel-f7b151d4-3de2-44bb-b5c2-0849a21f9866">…</button>
           - unexpected value "inactive"


      180 |  await expect(page.getByRole('tab')).toHaveCount(2);await expect(input(page)).toBeFocused();await command(page,"printf 'SECOND_TAB\\n'",'SECOND_TAB');
      181 |  await page.getByRole('button',{name:'タブ名を変更',exact:true}).click();await expect(page.getByLabel('新しい名前')).toBeFocused();await page.getByLabel('新しい名前').fill('調査タブ');await page.getByRole('button',{name:'名前を保存',exact:true}).click();await expect(page.getByRole('tab',{selected:true})).toContainText('調査タブ');
    > 182 |  await page.getByRole('button',{name:'タブを前へ',exact:true}).click();await expect(page.getByRole('tab').first()).toContainText('調査タブ');await expect(page.getByRole('tab',{selected:true})).toBeFocused();
          |                                                                                                                                                                                         ^
      183 |  await page.getByRole('button',{name:'右に分割',exact:true}).click();await page.getByRole('button',{name:'作成して起動',exact:true}).click();
      184 |  await expect(page.getByLabel('このタブのペイン（選択して表示）').locator('option')).toHaveCount(2);await expect(input(page)).toBeFocused();await command(page,"printf 'RIGHT_PANE\\n'",'RIGHT_PANE');
      185 |  await page.getByRole('button',{name:'ペイン名を変更',exact:true}).click();await page.getByLabel('新しい名前').fill('右の端末');await page.getByRole('button',{name:'名前を保存',exact:true}).click();await expect(page.getByLabel('このタブのペイン（選択して表示）')).toContainText('右の端末');
        at /workspaces/sodashiitsu-rust/web/tests/browser.spec.ts:182:185

    attachment #1: screenshot (image/png) ──────────────────────────────────────────────────────────
    test-results/browser-workspace-tabs-add-c6a09-eorder-and-close-real-panes/test-failed-1.png
    ────────────────────────────────────────────────────────────────────────────────────────────────

    Error Context: test-results/browser-workspace-tabs-add-c6a09-eorder-and-close-real-panes/error-context.md


  1 failed
    tests/browser.spec.ts:174:1 › workspace tabs add, split, name, reorder and close real panes ────
```

### deleted-created

```text

Running 1 test using 1 worker

(node:2446411) Warning: The 'NO_COLOR' env is ignored due to the 'FORCE_COLOR' env being set.
(Use `node --trace-warnings ...` to show where the warning was created)


[1/1] tests/browser.spec.ts:198:1 › a delayed created pane deleted by another client never leaves the browser on a missing selection
  1) tests/browser.spec.ts:198:1 › a delayed created pane deleted by another client never leaves the browser on a missing selection 

    Error: expect(locator).toHaveAttribute(expected) failed

    Locator: getByRole('tab', { selected: true })
    Expected: "tab-dc9e31bf-6d9e-4d64-a581-75bc307329d4"
    Timeout: 8000ms
    Error: element(s) not found

    Call log:
      - Expect "toHaveAttribute" getByRole('tab', { selected: true }) with timeout 8000ms
      - waiting for getByRole('tab', { selected: true })


      205 |  const response=await page.request.post(soda.url+'/api/v1/workspace-operations',{data:{op:'close_tab',tab_id:created.id}});expect(response.status()).toBe(200);
      206 |  await expect(page.locator('[role=tab]')).toHaveCount(1);release();await expect(page.getByRole('dialog')).not.toBeVisible();
    > 207 |  await expect(page.getByRole('tab',{selected:true})).toHaveAttribute('id',`tab-${originalTab}`);await expect(output(page)).toContainText('KEEP_EXISTING_PANE');await expect(page.getByRole('alert')).toContainText('操作対象がなくなりました');
          |                                                      ^
      208 |  await expect(page.getByRole('button',{name:'ペインを閉じる',exact:true})).toBeEnabled();
      209 | });
      210 |
        at /workspaces/sodashiitsu-rust/web/tests/browser.spec.ts:207:54

    attachment #1: screenshot (image/png) ──────────────────────────────────────────────────────────
    test-results/browser-a-delayed-created--1ce5e-wser-on-a-missing-selection/test-failed-1.png
    ────────────────────────────────────────────────────────────────────────────────────────────────

    Error Context: test-results/browser-a-delayed-created--1ce5e-wser-on-a-missing-selection/error-context.md


  1 failed
    tests/browser.spec.ts:198:1 › a delayed created pane deleted by another client never leaves the browser on a missing selection 
```

### created-attention

```text

Running 1 test using 1 worker

(node:2447857) Warning: The 'NO_COLOR' env is ignored due to the 'FORCE_COLOR' env being set.
(Use `node --trace-warnings ...` to show where the warning was created)


[1/1] tests/browser.spec.ts:211:1 › a delayed add result preserves a manually focused inactive tab after closing the pending dialog
  1) tests/browser.spec.ts:211:1 › a delayed add result preserves a manually focused inactive tab after closing the pending dialog 

    Error: expect(locator).toHaveAttribute(expected) failed

    Locator:  getByRole('tab', { selected: true })
    Expected: "tab-805e24d2-4878-4822-8347-3f30f99c2aa7"
    Received: "tab-12be01d2-f29c-48e7-915e-6ce58ddd03cb"
    Timeout:  8000ms

    Call log:
      - Expect "toHaveAttribute" getByRole('tab', { selected: true }) with timeout 8000ms
      - waiting for getByRole('tab', { selected: true })
        20 × locator resolved to <button role="tab" tabindex="0" type="button" aria-selected="true" id="tab-12be01d2-f29c-48e7-915e-6ce58ddd03cb" aria-controls="panel-12be01d2-f29c-48e7-915e-6ce58ddd03cb">…</button>
           - unexpected value "tab-12be01d2-f29c-48e7-915e-6ce58ddd03cb"


      217 |  await page.getByRole('button',{name:'閉じる',exact:true}).click();await expect(page.getByRole('tab',{selected:true})).toBeFocused();await page.keyboard.press('Home');
      218 |  const inactive=page.locator(`#tab-${original}`);await expect(inactive).toBeFocused();await expect(inactive).toHaveAttribute('aria-selected','false');
    > 219 |  release();await expect(page.getByRole('button',{name:'＋ タブ追加',exact:true})).toBeEnabled();await expect(page.getByRole('tab',{selected:true})).toHaveAttribute('id',selectedId!);await expect(inactive).toBeFocused();expect(posts).toBe(1);
          |                                                                                                                                                ^
      220 | });
      221 |
        at /workspaces/sodashiitsu-rust/web/tests/browser.spec.ts:219:144

    attachment #1: screenshot (image/png) ──────────────────────────────────────────────────────────
    test-results/browser-a-delayed-add-resu-fd83c--closing-the-pending-dialog/test-failed-1.png
    ────────────────────────────────────────────────────────────────────────────────────────────────

    Error Context: test-results/browser-a-delayed-add-resu-fd83c--closing-the-pending-dialog/error-context.md


  1 failed
    tests/browser.spec.ts:211:1 › a delayed add result preserves a manually focused inactive tab after closing the pending dialog 
```

### dialog-error-focus

```text

Running 1 test using 1 worker

(node:2469445) Warning: The 'NO_COLOR' env is ignored due to the 'FORCE_COLOR' env being set.
(Use `node --trace-warnings ...` to show where the warning was created)


[1/1] tests/browser.spec.ts:236:1 › stale dialog targets and malformed topology replies stay visible without retargeting a pane
  1) tests/browser.spec.ts:236:1 › stale dialog targets and malformed topology replies stay visible without retargeting a pane 

    Error: expect(received).toBe(expected) // Object.is equality

    Expected: true
    Received: false

    Call Log:
    - Timeout 8000ms exceeded while waiting on the predicate

      242 |  await page.getByRole('button',{name:'取り消し',exact:true}).click();await expect(output(page)).toContainText('UNCHANGED_ORIGINAL');
      243 |  await page.route('**/api/v1/workspace-operations',async route=>{await route.fulfill({status:200,contentType:'application/json',body:'{"updated":"true"}'});});
    > 244 |  await page.getByRole('button',{name:'タブ名を変更',exact:true}).click();await page.getByLabel('新しい名前').fill('invalid-result');await page.getByRole('button',{name:'名前を保存',exact:true}).click();await expect(page.getByRole('dialog').getByRole('alert')).toContainText('画面の更新を検証できませんでした');await expect(page.getByRole('button',{name:'名前を保存',exact:true})).toBeEnabled();await expect.poll(()=>page.getByRole('dialog').evaluate(element=>element.contains(document.activeElement))).toBe(true);expect(browserPosts).toBe(1);
          |                                                                                                                                                                                                                                                                                                                                                                                                                                                                                  ^
      245 |  await page.getByRole('button',{name:'取り消し',exact:true}).click();await page.unroute('**/api/v1/workspace-operations');expect((await state(page,soda)).snapshot.workspaces[0]!.tabs[0]!.label).toBe('');
      246 |  await page.getByRole('button',{name:'＋ タブ追加',exact:true}).click();await page.getByLabel('起動するプログラム').fill(join(soda.directory,'no-program'));await page.getByRole('button',{name:'作成して起動',exact:true}).click();await expect(page.getByRole('dialog').getByRole('alert')).toContainText('操作結果を確認できませんでした');await expect(page.getByRole('button',{name:'取り消し',exact:true})).toBeEnabled();expect((await state(page,soda)).snapshot.workspaces[0]!.tabs).toHaveLength(1);await page.getByRole('button',{name:'取り消し',exact:true}).click();
      247 | });
        at /workspaces/sodashiitsu-rust/web/tests/browser.spec.ts:244:466

    attachment #1: screenshot (image/png) ──────────────────────────────────────────────────────────
    test-results/browser-stale-dialog-targe-6197a--without-retargeting-a-pane/test-failed-1.png
    ────────────────────────────────────────────────────────────────────────────────────────────────

    Error Context: test-results/browser-stale-dialog-targe-6197a--without-retargeting-a-pane/error-context.md


  1 failed
    tests/browser.spec.ts:236:1 › stale dialog targets and malformed topology replies stay visible without retargeting a pane 
```

## 起動確認（smoke）
committed 5d37a29の隔離外部worktree/専用targetで17入口すべてpass。--webの全16case、--topologyのrelease実Rust3caseも成功。frontend88とRust topology3で91unique。config SHA eb7779f5…のexact bytes復元/external clean/非共有targetはresearch/external-env.json。新UIは既存--webが起動するため入口を重複追加しない。

```text
smoke: 20261115-native-web-workspace-controls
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
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && ./scripts/smoke --web

Running 16 tests using 1 worker

(node:2494112) Warning: The 'NO_COLOR' env is ignored due to the 'FORCE_COLOR' env being set.
(Use `node --trace-warnings ...` to show where the warning was created)


[1/16] tests/browser.spec.ts:39:1 › login, cancel, shell, native Unicode/IME/clipboard, focus and narrow geometry
[2/16] tests/browser.spec.ts:65:1 › stop/cancel/new run/delete and normal restart keep UUIDs without adopting a process
[3/16] tests/browser.spec.ts:77:1 › network reconnect gets a new connection and never replays an old input batch
[4/16] tests/browser.spec.ts:86:1 › malformed current frames stop input until explicit reconnect; logout revokes the other tab
[5/16] tests/browser.spec.ts:95:1 › failed start and oversized paste are visible failures without an implicit fallback
[6/16] tests/browser.spec.ts:102:1 › actual VT history, attributes, alternate screen and enhanced input reach the same raw process
[7/16] tests/browser.spec.ts:141:1 › repeated subscription failures stop automatic reconnect after six attempts
[8/16] tests/browser.spec.ts:148:1 › keyboard alone reaches dialogs, pane selection, history and copy after process exit
[9/16] tests/browser.spec.ts:158:1 › a pending first commit keeps select-all disabled and never focuses an unpainted terminal
[10/16] tests/browser.spec.ts:167:1 › malformed native wide-cell layout closes without rendering or ACK
[11/16] tests/browser.spec.ts:176:1 › workspace tabs add, split, name, reorder and close real panes
[12/16] tests/browser.spec.ts:198:1 › a delayed created pane deleted by another client never leaves the browser on a missing selection
[13/16] tests/browser.spec.ts:211:1 › a delayed add result preserves a manually focused inactive tab after closing the pending dialog
[14/16] tests/browser.spec.ts:222:1 › keyboard alone manages tabs and panes in a narrow viewport without leaking UI keys
[15/16] tests/browser.spec.ts:236:1 › stale dialog targets and malformed topology replies stay visible without retargeting a pane
[16/16] tests/browser.spec.ts:249:1 › a failed late reply keeps a different tab focus and never resends an accepted add
  16 passed (1.2m)
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && ./scripts/smoke --topology

running 3 tests
...
test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.97s

smoke: pass (exit 0, 17 本)
```

## 未検証の穴（skip / 環境不足）
- 親T6は継続中。現在の単一selected表示を整理するUIで、空間同時表示/ratio/zoom・画像/ファイル/ask/display/全設定等は後続。
- Linux/Chromiumの隔離fixture。3OS実機/支援技術の組合せ/実OS IME/desktopとformal性能比較・配布は親の後続受入。APGパターン採用を実機全数のa11y検証と同一視しない。
- Node互換/初回引継ぎを含まない。人間レビュー未実施。全親task完了までpush/PRなし。
