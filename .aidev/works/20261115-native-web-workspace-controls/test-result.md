# テスト結果: Webタブ・ペイン操作

## 最終review R1修正後の検証
- domain: 17 passed（research/r1-final-domain.txt）、同数でUUIDが異なる集合も拒否する追加入力確認成功（r1-same-count-different-id.txt）。
- server runtime: 61 passed（r1-final-server.txt）。キュー内の先行split後の集合でcloseを拒否するunitと実HTTPの無副作用409を含む。
- frontend unit: 74 passed（r1-final-unit.txt）。条件付きcloseの単発要求とWS state_read、後続通知を巻き戻さない順序も検証。
- actual browser: 全19 passed（r1-final-browser-fixed.txt）。合計171unique、failed0/skipped0。外部smokeのtopology4はこのserver61に含まれるため重複計上しない。
- Vue build/typecheck / Rust release embedding、domain/server all-target clippy `-D warnings` / workspace all-target check / fmt成功。全browser fixtureは実配信JSとcurrent web/distのbyte一致を検査。
- T1 R2/cross R2とも指摘0。Root UIの追加修正もcrossで独立再点検した。

## 受け入れ基準ごとの判定
- AC1: pass。DOMのtab/pane位置、各実PTYの出力、手動tab確定とローカル選択維持。
- AC2: pass。追加/右下分割/実入力、取消で変更なし、存在しないprogramで増加なし。
- AC3: pass。名前/順序の実DOM、消えたdialog対象を別paneへすり替えず拒否、malformed結果も成功扱いしない。
- AC4: pass。確認したUUID集合をRust actor実行時に照合。通知済みなら送信前、通知未着でも409で副作用前に拒否し、現在の件数へ更新して利用者の再確定を待つ。両pane running/保存不変と、再確定後の閉鎖を実経路で確認。個別close/最後のworkspaceも確認。
- AC5: pass。単発要求/shape/epoch/予算、pendingを閉じた後の遅いsuccess/503が別focusを奪わない、消えた成功paneの選択修復。mutationの自動再送なし。
- AC6: 171unique/外部17smoke成功、fresh final R2指摘0。task commits 0bca361/3c064b7/5d37a29、修正7352932、local deliver記録を最後のcommitへ含める。
- AC-I1/I2: pass。開閉/取消/確定/pending closeの所有、古いnative closeイベントが再openしたdialogを消さない。
- AC-I3: pass。keyboardだけでtab/追加/分割/名前/順序/pane/tab close、UIキーをPTYへ漏らさない。端末Tab境界はCtrl+Shift+M/Shift+Tabで扱う。
- AC-I4: pass。初回paint前の入力禁止、opener/後継focus、keyed DOM移動のfocus保持、開いたformのasync errorから内部focusへ復帰。
- AC-I5: pass。390px横overflowなし、実DOM/ブラウザframeの観測、既存IME/clipboard/history維持。mobile-controls.pngをrootが目視した。

## 失敗と修正の証跡
R1前の91unique/test承認は最終review must1で取り消した。以前の結果はtest-result-r1-before.md / external-*-r1-before.*に保存。review→codingのstart/unapproveをCLIで記録した。

coding QAの全18browserでは17成功/keyboard1失敗（r1-final-browser.txt）。r1-stale-close-failure.pngは以前のnative closeイベントが再openしたmodal stateを消す実態を示す。決定的な保留closeイベント試験を追加し、修正後に全19成功。型試験のtoSortedはES2022方針に合わせcopy+sortへ直した（r1-build.txt）。旧keyboard固定行高やTab経路の試験修正はD8/D9に記録。

以下は9種のfix-only負対照の生出力。各回で他のbuild/edit/reviewを重ねず、source/compiled assetsのexact SHA復元後にVue/Rustを再buildして正対照を通した。初期6種はR1前のcurrent契約時点の証拠で、R1後の集合条件/確認更新/native closeの3種は修正candidateの証拠。各restoration.jsonと*-fix.patchが対象差分/復元SHAを持つ。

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

### close-set-server

```text

Running 1 test using 1 worker

(node:2562902) Warning: The 'NO_COLOR' env is ignored due to the 'FORCE_COLOR' env being set.
(Use `node --trace-warnings ...` to show where the warning was created)


[1/1] tests/browser.spec.ts:269:1 › the server rejects an unseen changed close set before any pane exits and the UI asks again
  1) tests/browser.spec.ts:269:1 › the server rejects an unseen changed close set before any pane exits and the UI asks again 

    Error: expect(locator).toContainText(expected) failed

    Locator: getByRole('dialog').getByRole('alert')
    Expected substring: "対象の端末が変わりました"
    Timeout: 8000ms
    Error: element(s) not found

    Call log:
      - Expect "toContainText" getByRole('dialog').getByRole('alert') with timeout 8000ms
      - waiting for getByRole('dialog').getByRole('alert')


      275 |  const split=await page.request.post(soda.url+'/api/v1/workspace-operations',{data:{op:'split_pane',pane_id:p1,direction:'down',ratio:0.5,cwd:soda.project,shell:'/bin/sh'}});expect(split.status()).toBe(200);const p2=(await split.json() as {pane_id:string}).pane_id;const before=await state(page,soda);
      276 |  await expect.poll(()=>delayed!==null).toBe(true);await expect(page.locator('[role=tab]')).toContainText('1端末');
    > 277 |  await page.getByRole('button',{name:'終了して閉じる',exact:true}).click();await expect(page.getByRole('dialog').getByRole('alert')).toContainText('対象の端末が変わりました');await expect(page.getByRole('dialog')).toContainText('このタブの2端末');await expect(page.getByRole('button',{name:'終了して閉じる',exact:true})).toBeEnabled();expect(closes).toHaveLength(1);expect(closes[0]!.expected_pane_ids).toEqual([p1]);
          |                                                                                                                               ^
      278 |  expect(await state(page,soda)).toEqual(before);for(const pane of [p1,p2])expect((await status(page,soda,pane)).status).toBe('running');
      279 |  hold=false;const pending=delayed as {route:WebSocketRoute;data:string|Buffer}|null;if(pending)pending.route.send(pending.data);
      280 |  await page.getByRole('button',{name:'終了して閉じる',exact:true}).click();await expect(page.getByRole('heading',{name:'作業を始める',exact:true})).toBeVisible();expect(closes).toHaveLength(2);expect((closes[1]!.expected_pane_ids as string[]).slice().sort()).toEqual([p1,p2].slice().sort());
        at /workspaces/sodashiitsu-rust/web/tests/browser.spec.ts:277:127

    attachment #1: screenshot (image/png) ──────────────────────────────────────────────────────────
    test-results/browser-the-server-rejects-9b344-exits-and-the-UI-asks-again/test-failed-1.png
    ────────────────────────────────────────────────────────────────────────────────────────────────

    Error Context: test-results/browser-the-server-rejects-9b344-exits-and-the-UI-asks-again/error-context.md


  1 failed
    tests/browser.spec.ts:269:1 › the server rejects an unseen changed close set before any pane exits and the UI asks again 
```

### close-set-refresh

```text

Running 1 test using 1 worker

(node:2565182) Warning: The 'NO_COLOR' env is ignored due to the 'FORCE_COLOR' env being set.
(Use `node --trace-warnings ...` to show where the warning was created)


[1/1] tests/browser.spec.ts:269:1 › the server rejects an unseen changed close set before any pane exits and the UI asks again
  1) tests/browser.spec.ts:269:1 › the server rejects an unseen changed close set before any pane exits and the UI asks again 

    Error: expect(locator).toContainText(expected) failed

    Locator: getByRole('dialog').getByRole('alert')
    Expected substring: "対象の端末が変わりました"
    Received string:    "実行状態が変わりました。対象を選び直してください。"
    Timeout: 8000ms

    Call log:
      - Expect "toContainText" getByRole('dialog').getByRole('alert') with timeout 8000ms
      - waiting for getByRole('dialog').getByRole('alert')
        20 × locator resolved to <p role="alert" class="error">実行状態が変わりました。対象を選び直してください。</p>
           - unexpected value "実行状態が変わりました。対象を選び直してください。"


      275 |  const split=await page.request.post(soda.url+'/api/v1/workspace-operations',{data:{op:'split_pane',pane_id:p1,direction:'down',ratio:0.5,cwd:soda.project,shell:'/bin/sh'}});expect(split.status()).toBe(200);const p2=(await split.json() as {pane_id:string}).pane_id;const before=await state(page,soda);
      276 |  await expect.poll(()=>delayed!==null).toBe(true);await expect(page.locator('[role=tab]')).toContainText('1端末');
    > 277 |  await page.getByRole('button',{name:'終了して閉じる',exact:true}).click();await expect(page.getByRole('dialog').getByRole('alert')).toContainText('対象の端末が変わりました');await expect(page.getByRole('dialog')).toContainText('このタブの2端末');await expect(page.getByRole('button',{name:'終了して閉じる',exact:true})).toBeEnabled();expect(closes).toHaveLength(1);expect(closes[0]!.expected_pane_ids).toEqual([p1]);
          |                                                                                                                               ^
      278 |  expect(await state(page,soda)).toEqual(before);for(const pane of [p1,p2])expect((await status(page,soda,pane)).status).toBe('running');
      279 |  hold=false;const pending=delayed as {route:WebSocketRoute;data:string|Buffer}|null;if(pending)pending.route.send(pending.data);
      280 |  await page.getByRole('button',{name:'終了して閉じる',exact:true}).click();await expect(page.getByRole('heading',{name:'作業を始める',exact:true})).toBeVisible();expect(closes).toHaveLength(2);expect((closes[1]!.expected_pane_ids as string[]).slice().sort()).toEqual([p1,p2].slice().sort());
        at /workspaces/sodashiitsu-rust/web/tests/browser.spec.ts:277:127

    attachment #1: screenshot (image/png) ──────────────────────────────────────────────────────────
    test-results/browser-the-server-rejects-9b344-exits-and-the-UI-asks-again/test-failed-1.png
    ────────────────────────────────────────────────────────────────────────────────────────────────

    Error Context: test-results/browser-the-server-rejects-9b344-exits-and-the-UI-asks-again/error-context.md


  1 failed
    tests/browser.spec.ts:269:1 › the server rejects an unseen changed close set before any pane exits and the UI asks again 
```

### close-event

```text

Running 1 test using 1 worker

(node:2613525) Warning: The 'NO_COLOR' env is ignored due to the 'FORCE_COLOR' env being set.
(Use `node --trace-warnings ...` to show where the warning was created)


[1/1] tests/browser.spec.ts:283:1 › a delayed native close event cannot clear a newly reopened confirmation
  1) tests/browser.spec.ts:283:1 › a delayed native close event cannot clear a newly reopened confirmation 

    Error: expect(locator).toBeVisible() failed

    Locator: getByRole('heading', { name: 'ペインを閉じますか？', exact: true })
    Expected: visible
    Timeout: 8000ms
    Error: element(s) not found

    Call log:
      - Expect "toBeVisible" getByRole('heading', { name: 'ペインを閉じますか？', exact: true }) with timeout 8000ms
      - waiting for getByRole('heading', { name: 'ペインを閉じますか？', exact: true })


      285 |  await page.getByRole('dialog').evaluate(element=>{Reflect.set(window,'__isolatedCloseHeld',false);element.addEventListener('close',event=>{if(!Reflect.get(window,'__isolatedCloseHeld')){Reflect.set(window,'__isolatedCloseHeld',true);event.stopImmediatePropagation();}},true);});
      286 |  await page.keyboard.press('Escape');await expect.poll(()=>page.evaluate(()=>Reflect.get(window,'__isolatedCloseHeld'))).toBe(true);await expect(page.getByRole('button',{name:'ペインを閉じる',exact:true})).toBeFocused();await page.keyboard.press('Enter');await expect(page.getByRole('heading',{name:'ペインを閉じますか？',exact:true})).toBeVisible();
    > 287 |  await page.getByRole('dialog').evaluate(element=>element.dispatchEvent(new Event('close')));await expect(page.getByRole('heading',{name:'ペインを閉じますか？',exact:true})).toBeVisible();await expect(page.getByRole('dialog')).toHaveJSProperty('open',true);await expect(page.getByRole('button',{name:'取り消し',exact:true})).toBeFocused();
          |                                                                                                                                                                     ^
      288 |  await page.keyboard.press('Tab');await page.keyboard.press('Enter');await expect(page.getByRole('heading',{name:'作業を始める',exact:true})).toBeVisible();await expect(page.getByRole('dialog')).not.toBeVisible();
      289 | });
      290 |
        at /workspaces/sodashiitsu-rust/web/tests/browser.spec.ts:287:165

    attachment #1: screenshot (image/png) ──────────────────────────────────────────────────────────
    test-results/browser-a-delayed-native-c-38352-newly-reopened-confirmation/test-failed-1.png
    ────────────────────────────────────────────────────────────────────────────────────────────────

    Error Context: test-results/browser-a-delayed-native-c-38352-newly-reopened-confirmation/error-context.md


  1 failed
    tests/browser.spec.ts:283:1 › a delayed native close event cannot clear a newly reopened confirmation 
```

### close-set-server domain

```text
   Compiling sodashitsu-domain v0.1.0 (/workspaces/sodashiitsu-rust/crates/domain)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.77s
     Running tests/operations.rs (target/debug/build/sodashitsu-domain/b069c841292db2bd/out/operations-b069c841292db2bd)

running 1 test
test conditional_close_requires_the_exact_confirmed_set_before_deletion ... FAILED

failures:

---- conditional_close_requires_the_exact_confirmed_set_before_deletion stdout ----

thread 'conditional_close_requires_the_exact_confirmed_set_before_deletion' (2561840) panicked at crates/domain/tests/operations.rs:364:9:
assertion failed: matches!(changed.document.plan(Edit::CloseTab
    { tab_id, expected_pane_ids: Some(expected) }, 4),
    Err(EditError::Conflict))
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    conditional_close_requires_the_exact_confirmed_set_before_deletion

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 6 filtered out; finished in 0.00s

error: test failed, to rerun pass `-p sodashitsu-domain --test operations`
```

## 起動確認（smoke）
修正candidate7352932の隔離外部worktree/専用targetで17入口すべて成功。--web全19/--topology全4も成功。config eb7779f5… exact bytes復元、external clean、rootとCargo target非共有はresearch/external-env.json。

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

Running 19 tests using 1 worker

(node:2650941) Warning: The 'NO_COLOR' env is ignored due to the 'FORCE_COLOR' env being set.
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
  19 passed (1.3m)
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && ./scripts/smoke --topology

running 4 tests
....
test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.99s

smoke: pass (exit 0, 17 本)
```
新UIは既存--webが全19caseを実起動するため入口を重複追加しない。

## 未検証の穴
- 親T6は継続。単一selected表示の操作UIで、同時空間配置/ratio/zoom・画像/ファイル/ask/display/全設定等は後続。
- Linux/Chromium fixture。3OS実機/支援技術の組合せ/実OS IME/desktop/formal性能比較・配布は後続。Rust処理の変更に合わせdomain/server runtimeを再実行し、変更していないauth-only feature matrixは再実行していない。
- Node互換/初回引継ぎは含まない。人間レビュー未実施。全親task完了までpush/PRなし。
