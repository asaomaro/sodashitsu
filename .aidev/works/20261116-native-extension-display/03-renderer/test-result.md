# テスト結果: 固定renderer producer

## 実行したもの
- T3 pure/実DOM32件、T4実native server/frame browser10件とassets3件の45 uniqueは成功（各positive raw）。typecheck/build/fmt/clippyも成功。
- 正式testでstatic formのTab到達/Enter送信を追加したところ、Tab到達がFAILED（1件）。scriptのtabIndex=-1をstaticにも設定していた。修正前の現物Host/実served frameで再現した。

## 失敗の証跡
```text

Running 1 test using 1 worker

(node:2142499) Warning: The 'NO_COLOR' env is ignored due to the 'FORCE_COLOR' env being set.
(Use `node --trace-warnings ...` to show where the warning was created)


[1/1] tests/display-frame.spec.ts:126:1 › static form is reachable from the parent head with Tab and submits with Enter
  1) tests/display-frame.spec.ts:126:1 › static form is reachable from the parent head with Tab and submits with Enter 

    Error: expect(locator).toBeFocused() failed

    Locator:  locator('iframe').contentFrame().getByRole('textbox', { name: '入力' })
    Expected: focused
    Received: inactive
    Timeout:  8000ms

    Call log:
      - Expect "toBeFocused" locator('iframe').contentFrame().getByRole('textbox', { name: '入力' }) with timeout 8000ms
      - waiting for locator('iframe').contentFrame().getByRole('textbox', { name: '入力' })
        20 × locator resolved to <input value="" name="text"/>
           - unexpected value "inactive"


      133 |     await page.keyboard.press('Tab');
      134 |   }
    > 135 |   await expect(field).toBeFocused(); await page.keyboard.insertText('keyboard'); await page.keyboard.press('Enter');
          |                       ^
      136 |   await expect.poll(() => events(page)).toEqual(['ready', { action: 'keyboard', data: { text: 'keyboard' } }]);
      137 | });
      138 |
        at /workspaces/sodashiitsu-rust/web/tests/display-frame.spec.ts:135:23

    attachment #1: screenshot (image/png) ──────────────────────────────────────────────────────────
    test-results/display-frame-static-form--72efd--Tab-and-submits-with-Enter/test-failed-1.png
    ────────────────────────────────────────────────────────────────────────────────────────────────

    Error Context: test-results/display-frame-static-form--72efd--Tab-and-submits-with-Enter/error-context.md


  1 failed
    tests/display-frame.spec.ts:126:1 › static form is reachable from the parent head with Tab and submits with Enter 

```

## 起動確認（smoke）
91dc71cの外部committed smokeを実行中。新keyboard受入を含まないため、現時点では本子を合格にしない。

## 未検証の穴（skip / 環境不足）
static keyboard修正/再検証を行い、全criterionの正式記録、fresh final、実nativeAPI/SDK→Vueとの結合は04/親へ残す。
