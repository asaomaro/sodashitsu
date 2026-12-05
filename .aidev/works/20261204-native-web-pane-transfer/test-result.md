# テスト結果 — Webの端末ペイン移動

## 実行したもの
- `cargo fmt -- --check`、`cargo test --release --locked -p sodashitsu-server --lib web_pane_transfer`: 3 passed / 0 failed / 0 ignored、261.713秒（compile含む）。root実UID・私有HOME/tmp/XDG、既存release target。記録: `.git/aidev-notification-fixtures/local-work-inspection-primary/web-pane-transfer-t1-server-v1.{log,json}`。
- 既存の関連TUI試験1件（下記）: 修正前1 failed、exit101、4.645秒。未知API404期待が通常API公開後の400と不整合。

## 受け入れ基準ごとの判定
最終利用操作は未検証。T1の通常HTTP/read-only・normal/session/bridge・run/zoom・shape/body境界のみ確認済み。

## 失敗の証跡
T1 taskcheck R1の指摘をrootが修正前に実行。原本ログ/receipt SHA保持、次は期待値の修正後にこの関連1件だけを再実行する。

```text
$ cargo test --release --locked -p sodashitsu-server --lib private_transfer_new_tab_preserves_runs_and_rejects_stale_plan -- --nocapture
running 1 test

thread 'runtime::bridge::local_tui::tests::pane_transfer::private_transfer_new_tab_preserves_runs_and_rejects_stale_plan' (33754) panicked at crates/server/src/runtime/bridge/local_tui/tests/pane_transfer.rs:108:5:
assertion `left == right` failed
  left: 400
 right: 404
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
test runtime::bridge::local_tui::tests::pane_transfer::private_transfer_new_tab_preserves_runs_and_rejects_stale_plan ... FAILED

failures:

failures:
    runtime::bridge::local_tui::tests::pane_transfer::private_transfer_new_tab_preserves_runs_and_rejects_stale_plan

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 1568 filtered out; finished in 0.03s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

## 起動確認（smoke）
未実施。T3コミット後に外部worktreeの正式結合を実行する。

## 未検証の穴（skip / 環境不足）
Vue/T3と正式受入は未着手。新機能の全guard変異、変更しないTUI/domain/他OSの全面検証は範囲外。

## T1関連試験の二つ目の失敗（修正前の生出力）
404期待修正後、同じ既存試験の後半でworktree_unavailable/different_worktreeが不一致。227.927秒、exit101。後続のguard試験はrunnerが先頭失敗で停止したため未実行。原因をfixtureのGit探索境界と製品差分で切り分ける。原本ログは `web-pane-transfer-t1-http-expectation-green-v1.{log,json}`。

```text
$ cargo test --release --locked -p sodashitsu-server --lib private_transfer_new_tab_preserves_runs_and_rejects_stale_plan
running 1 test
test runtime::bridge::local_tui::tests::pane_transfer::private_transfer_new_tab_preserves_runs_and_rejects_stale_plan ... FAILED

failures:

---- runtime::bridge::local_tui::tests::pane_transfer::private_transfer_new_tab_preserves_runs_and_rejects_stale_plan stdout ----

thread 'runtime::bridge::local_tui::tests::pane_transfer::private_transfer_new_tab_preserves_runs_and_rejects_stale_plan' (36492) panicked at crates/server/src/runtime/bridge/local_tui/tests/pane_transfer.rs:279:5:
assertion `left == right` failed
  left: String("worktree_unavailable")
 right: "different_worktree"
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    runtime::bridge::local_tui::tests::pane_transfer::private_transfer_new_tab_preserves_runs_and_rejects_stale_plan

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 1568 filtered out; finished in 0.16s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

## T1再確認の結果
- `web-pane-transfer-git-discovery-diagnosis-v1`: exit0/0.048秒。製品の固定Git queryと同じenvで、repo内.git配下はexit0・inside-work-tree=false、repo外/tmpはexit128/not a git repository。rootのfixture配置の影響を確認した。
- `web-pane-transfer-t1-http-expectation-green-v2`: exit0/5.852秒。HOME/tmp/XDGをrepo外の専用0700ディレクトリに移し、**同じ修正済みbinary**で既存移動1件と変更した認証guard1件だけを実行、2 passed / 0 failed。fmt pass。その他の成功済み2件は再実行していない。
- T1の固有試験数は **4**（新規3 + 既存関連1）。回数の再加算をしない。独立taskcheck R2 0件。既存の未使用/deprecated警告は残るが、今回追加したCopy drop警告は解消。

## T2実装単位の確認
- `pnpm --dir web build`（vue-tsc込み）と `pnpm --dir web exec vitest run tests/pane-transfer.test.ts tests/pane-transfer-operation.test.ts tests/client.test.ts`: exit0、12.801秒。wire3・lifetime2・client179 = **184 passed /0 failed**。root実UID、repo外0700 HOME/tmp/XDG。記録 `web-pane-transfer-t2-web-v1.{log,json}`。生成app.js/cssを本体と同じtaskに含める。
- T2独立taskcheck R1は0。実配信DOMとcompositionイベント境界・focus/PTY入力・再接続後の実結果照合は未実施、T3の正式結合にまとめる。

## T3準備と配布候補
- shell構文・Vue/TS型検査・Playwright列挙・diff-check: `web-pane-transfer-t3-static-v1` exit0、8.153秒、browser3件を列挙。実利用操作の実行ではない。
- `cargo build --release --locked -p sodashitsu-server --bin soda`: `web-pane-transfer-shipping-v1` exit0、129.916秒、製品HEAD `7eeda4ba865353331e2e31349832e6311de2d12d`。固定候補は `.git/aidev-notification-fixtures/web-pane-transfer-primary/candidate-v1/manifest.json`。soda・CLI・配信Web3点の識別を一度保存。
- CLIはserver/TUIを依存に含まない既存の証明と、CLI build HEADからCargo入力とそれ以外のcrateが不変である照合により旧候補から再利用。初回manifestのbuild HEADとSHAを保存。T3はfixture/docsのみで製品入力を変更しない。
- T3準備taskは完了したが、正式外部worktree結合と全ACの受入はこれから実施する。既存--web全件と専用--web-pane-transferを重ねて実行しない。

## 正式browser R1（修正前）
root/外部WT同じcommit fda00b2c、固定candidate-v1製品7eeda4ba。exit4、33.738秒。既存タブ/新規タブの成功後にdialogが残る2 failed、応答喪失/物理再接続/Verify/遅いBegin/別選択/logout境界の1 passed。SHA固定5点・source不変・aidev config bytes/mode復元済。失敗snapshot/screenshotは `.git/aidev-notification-fixtures/web-pane-transfer-primary/formal-v1-artifacts/browser/` に修正前保存した。

```text
$ ./scripts/aidev smoke # committed external WT: ./scripts/smoke --web-pane-transfer
Running 3 tests using 1 worker

[1/3] tests/web-pane-transfer.spec.ts:21:1 › keyboard cancellation, isolated input and existing tab transfer
  1) tests/web-pane-transfer.spec.ts:21:1 › keyboard cancellation, isolated input and existing tab transfer

    Error: expect(locator).not.toBeVisible() failed

    Locator:  getByRole('dialog', { name: '別のタブへ移す', exact: true })
    Expected: not visible
    Received: visible
    Timeout:  8000ms

    Call log:
      - Expect "not toBeVisible" getByRole('dialog', { name: '別のタブへ移す', exact: true }) with timeout 8000ms
      - waiting for getByRole('dialog', { name: '別のタブへ移す', exact: true })
        20 × locator resolved to <dialog open="" data-v-1610c44a="" data-v-243b0990="" class="transfer-dialog" aria-labelledby="transfer-title">…</dialog>
           - unexpected value "visible"


      27 |  const ime=await dialog(page).getByLabel('移動先').evaluate(el=>{el.dispatchEvent(new CompositionEvent('compositionstart',{bubbles:true}));const enter=new KeyboardEvent('keydown',{key:'Enter',isComposing:true,bubbles:true,cancelable:true}),escape=new KeyboardEvent('keydown',{key:'Escape',isComposing:true,bubbles:true,cancelable:true});el.dispatchEvent(enter);el.dispatchEvent(escape);el.dispatchEvent(new CompositionEvent('compositionend',{bubbles:true}));return [enter.defaultPrevented,escape.defaultPrevented];});expect(ime).toEqual([true,true]);await expect(dialog(page)).toBeVisible();expect(wire.bytes().length).toBe(bytes);
      28 |  await choose(page,ws.id,'existing',target,true);await expect(dialog(page)).toContainText('元のタブを閉じます');await tabTo(page,button(page,'取り消し'));await page.keyboard.press('Enter');await expect(dialog(page)).not.toBeVisible();expect(ops.filter(x=>x==='apply')).toHaveLength(0);
    > 29 |  await tabTo(page,opener(page));await page.keyboard.press('Enter');await expect(dialog(page).getByLabel('移動先')).toBeVisible();await choose(page,ws.id,'existing',target,true);await tabTo(page,button(page,'移す'));await page.keyboard.press('Enter');await expect(dialog(page)).not.toBeVisible();await expect(activePane(page)).toHaveAttribute('data-pane-id',source.id);await painted(page,'AFTER_TRANSFER');
         |                                                                                                                                                                                                                                                                                     ^
      30 |  const current=await state(page,soda);expect(current.snapshot.workspaces[0]!.tabs.find(t=>t.id===target)!.panes.some(p=>p.id===source.id)).toBe(true);expect(current.snapshot.workspaces[0]!.tabs.some(t=>t.id===ws.tabs[0]!.id)).toBe(false);expect((await status(page,soda,source.id)).run_id).toBe(run);expect(ops.filter(x=>x==='apply')).toHaveLength(1);expect(wire.sent.some(f=>f.method==='pane_input'&&(f.params as {pane_id:string;run_id:string}).pane_id===source.id&&(f.params as {run_id:string}).run_id===run)).toBe(true);
      31 | });
      32 |
        at /workspaces/sodashitsu-local-work-smoke-dec04/web/tests/web-pane-transfer.spec.ts:29:277

    attachment #1: screenshot (image/png) ──────────────────────────────────────────────────────────
    test-results/web-pane-transfer-keyboard-2cd02-t-and-existing-tab-transfer/test-failed-1.png
    ────────────────────────────────────────────────────────────────────────────────────────────────

    Error Context: test-results/web-pane-transfer-keyboard-2cd02-t-and-existing-tab-transfer/error-context.md


[2/3] tests/web-pane-transfer.spec.ts:33:1 › new tab in same directory closes source workspace and persists on restart
  2) tests/web-pane-transfer.spec.ts:33:1 › new tab in same directory closes source workspace and persists on restart

    Error: expect(locator).not.toBeVisible() failed

    Locator:  getByRole('dialog', { name: '別のタブへ移す', exact: true })
    Expected: not visible
    Received: visible
    Timeout:  8000ms

    Call log:
      - Expect "not toBeVisible" getByRole('dialog', { name: '別のタブへ移す', exact: true }) with timeout 8000ms
      - waiting for getByRole('dialog', { name: '別のタブへ移す', exact: true })
        20 × locator resolved to <dialog open="" data-v-1610c44a="" data-v-243b0990="" class="transfer-dialog" aria-labelledby="transfer-title">…</dialog>
           - unexpected value "visible"


      34 |  test.setTimeout(90_000);await login(page,soda);await create(page,soda,'/bin/cat');await painted(page,'BEFORE_NEW_TAB');const source=(await state(page,soda)).snapshot.workspaces[0]!,pane=source.tabs[0]!.panes[0]!,run=(await status(page,soda,pane.id)).run_id;
      35 |  const res=await page.request.post(soda.url+'/api/v1/workspaces',{data:{cwd:soda.project,shell:'/bin/cat'}});expect(res.status()).toBe(201);const dest=await res.json();await expect(page.locator('.workspace-list button').filter({hasText:dest.pane_id.slice(0,8)})).toBeVisible();
    > 36 |  await open(page);await choose(page,dest.workspace_id,'new');await expect(dialog(page)).toContainText('元のワークスペースも閉じます');await button(page,'移す').click();await expect(dialog(page)).not.toBeVisible();await expect(activePane(page)).toHaveAttribute('data-pane-id',pane.id);await painted(page,'NEW_TAB_OUTPUT');
         |                                                                                                                                                                                        ^
      37 |  const moved=await state(page,soda);expect(moved.snapshot.workspaces.some(w=>w.id===source.id)).toBe(false);const destination=moved.snapshot.workspaces.find(w=>w.id===dest.workspace_id)!;const tab=destination.tabs.find(t=>t.panes.some(p=>p.id===pane.id))!;expect(tab.id).not.toBe(dest.tab_id);expect((await status(page,soda,pane.id)).run_id).toBe(run);
      38 |  await soda.stop();await soda.start();await page.goto(soda.url);await expect(page.locator('.connection')).toHaveText('接続済み');const restored=await state(page,soda);expect(restored.snapshot.workspaces.find(w=>w.id===dest.workspace_id)!.tabs.find(t=>t.id===tab.id)!.panes.some(p=>p.id===pane.id)).toBe(true);await expect(page.locator(`#tab-${tab.id}`)).toBeVisible();
      39 | });
        at /workspaces/sodashitsu-local-work-smoke-dec04/web/tests/web-pane-transfer.spec.ts:36:184

    attachment #1: screenshot (image/png) ──────────────────────────────────────────────────────────
    test-results/web-pane-transfer-new-tab--2cad4-ace-and-persists-on-restart/test-failed-1.png
    ────────────────────────────────────────────────────────────────────────────────────────────────

    Error Context: test-results/web-pane-transfer-new-tab--2cad4-ace-and-persists-on-restart/error-context.md


[3/3] tests/web-pane-transfer.spec.ts:41:1 › lost apply response is verified after physical reconnect without retry
  2 failed
    tests/web-pane-transfer.spec.ts:21:1 › keyboard cancellation, isolated input and existing tab transfer
    tests/web-pane-transfer.spec.ts:33:1 › new tab in same directory closes source workspace and persists on restart
  1 passed (31.9s)
smoke: fail (exit 1)
formal: root/WT committed HEAD fda00b2c6d0f4bfe88d8465fa3f3cc8845e4f163, fixed5 artifacts, product closure unchanged, config bytes/mode restored
```

## フォーカス修正のビルド確認
`web-pane-transfer-focus-green-build-v1` は Web build/typecheck自体はpass。続くdiff-checkのみ、転記した失敗ログの末尾空白4行でexit2（9.895秒）。文書転記の末尾空白を除去した。原本の生ログbytesとSHAはimmutable log/receiptに保持し、上の転載との差は末尾空白だけ。製品ビルドや成功済み単体試験は繰り返さず、diff-checkだけを確認する。

## 配布入力の整合確認
`web-pane-transfer-shipping-v2`はbuild開始前のclean検査でexit1（0.107秒）。focus修正のVue scoped style識別子が変わった生成CSSだけが未コミットだった。CSSをscope識別子を除いて旧版と比較し同一を確認した。生成済みCSSを追加コミットし、同じbuild入力から新しいlabelで開始する。原本Tracebackはimmutable log/receiptに保存。
