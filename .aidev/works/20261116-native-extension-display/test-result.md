# 親統合テスト結果: extension display

## 実行したもの
committed外部worktree @3b91e0d / 独立target、恒久22入口を実行。初回はbrowser全100件の途中で既存2件の退行を観測。全実行結果の収集後にcodingへ差し戻す。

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

## 起動確認（smoke）
初回進行中。結果をexternal-full-smoke.logへ収集中。成功扱いしない。

## 未検証の穴
ブラウザ以後の恒久入口、親全AC受入/独立reviewは未完了。正式資源/他OSと残native機能も未完了。
