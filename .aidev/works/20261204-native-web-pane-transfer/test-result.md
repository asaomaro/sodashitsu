# テスト結果 — Webの端末ペイン移動

**最新判定: PASS、最終独立R2残指摘0。** 最終製品feba707d/candidate-v3に対し外部WTの対象keyboard caseを正式R3で確認（8.625秒）。共通confirm focusを含む回帰RED→GREENを確認し、前回正式R2のnewtab/unknown等の2caseは影響外として証拠を継続する。Rust4 + Web184 + browser3 = **191 unique**、未解決0、範囲内skip0。下記は時点別の実行履歴。

## 実行したもの
- `cargo fmt -- --check`、`cargo test --release --locked -p sodashitsu-server --lib web_pane_transfer`: 3 passed / 0 failed / 0 ignored、261.713秒（compile含む）。root実UID・私有HOME/tmp/XDG、既存release target。記録: `.git/aidev-notification-fixtures/local-work-inspection-primary/web-pane-transfer-t1-server-v1.{log,json}`。
- 既存の関連TUI試験1件（下記）: 修正前1 failed、exit101、4.645秒。未知API404期待が通常API公開後の400と不整合。

## 受け入れ基準ごとの判定
T1記録時点では利用操作は未検証だった。T1の通常HTTP/read-only・normal/session/bridge・run/zoom・shape/body境界を確認し、最終利用操作は末尾の正式R2で受け入れた。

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
最終判定で今回の10 ACに未解決の穴はない。LinuxローカルChromiumのみ。IMEはcompositionイベント境界でOS実機IMEは主張しない。遠隔machine・他OS・ラベルdrag・ページ再読込みを越す操作記録・未変更TUI/domain全件・全guard変異は今回の範囲外。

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

## 正式browser R2（最終受入）
- `web-pane-transfer-shipping-v3`: build exit0/115.090秒、配布候補manifest `candidate-v2/manifest.json`、source/build HEAD `912df557786269a378f1bd711d4d645e480ff7d1`。v2というlabelの前回clean検査はbuild前停止で、実buildはv1とv3の2回だけ。
- `web-pane-transfer-formal-v2`: exit0/19.661秒、実ブラウザ3 passed（17.4秒）。私有HOME/tmp/XDGはrepo外、実UID、固定soda/CLI/Web3点。rootと外部WTは同じコミット、製品入力不変、manifest SHA固定、元aidev config bytes/mode復元済。
- pnpmがWTの開発用node_modules symlinkをreal hoist directoryとして扱えずpre-script install警告を出す。実Playwrightはその後3件すべて実行されpass。依存・config・symlinkは変更せず、警告をpass根拠にはしない。

### 起動確認の生出力
```text
smoke: 20261204-native-web-pane-transfer
$ cd /workspaces/sodashitsu-local-work-smoke-dec04 && ./scripts/smoke --web-pane-transfer
? Verifying lockfile against supply-chain policies (111 entries)...
Update available! 12.10.1 → 12.26.0.
Changelog: https://pnpm.io/v/12.26.0
To update, run: curl -fsSL https://get.pnpm.io/install.sh | sh -
✓ Lockfile passes supply-chain policies (111 entries in 1s)
Lockfile is up to date, resolution step is skipped
Already up to date
Error:   × installing dependencies
  ╰─▶ Failed to create directory at "/workspaces/sodashitsu-local-work-smoke-
      dec04/web/node_modules": workspace hoist directory is not a real
      directory

[WARN] The install that runs before scripts failed, so your node_modules may be out of sync with your lockfile. Set "verifyDepsBeforeRun: false" to skip this install.

Running 3 tests using 1 worker

[1/3] tests/web-pane-transfer.spec.ts:21:1 › keyboard cancellation, isolated input and existing tab transfer
[2/3] tests/web-pane-transfer.spec.ts:33:1 › new tab in same directory closes source workspace and persists on restart
[3/3] tests/web-pane-transfer.spec.ts:41:1 › lost apply response is verified after physical reconnect without retry
  3 passed (17.4s)
smoke: pass (exit 0)
formal: root/WT committed HEAD 912df557786269a378f1bd711d4d645e480ff7d1, fixed5 artifacts, product closure unchanged, config bytes/mode restored
```

### 最終AC判定
- AC1: pass — current screen/Beginの実UI、既存/新tab候補の識別、normal/session/bridge/接続失効/shape/bodyのRust試験、typed拒否/plan/所属のWeb試験。
- AC2: pass — keyboard existing-tabとsame-directory newtabの確認/取消/確定、自然なinput focus、ブラウザDOM echoと実HTTP Apply一回、同UUID/run。修正前2fail→同じ期待の修正後passを記録。
- AC3: pass — 既存tab/新tabの両経路、source tab/workspace閉鎖、サーバ正常再起動後の移動先tab/pane保存、遅いBegin中の別tab選択維持。
- AC4: pass — 一回だけ実Apply200を得てbrowser応答を喪失させ、close/reopenと同loginの物理WS再接続後にAfter Verify。Apply1/Verify1、古いBegin/別選択/logout/再loginの境界と現在接続のunitを確認。
- AC5: pass — 現行PTY/通常stateで同runに入出力継続、既存TUIの関連1件を通過。通常graph選択コードは不変更、既存client177ケースを含む179client試験を通過。
- AC-I1: pass — 起点ボタン、keyboard取消、close/reopen、受理後unknown保持と再照合。
- AC-I2: pass — native選択→Prepare→明示Apply、取消Apply0、unitの同期CAS/重複予約拒否、実Apply1。
- AC-I3: pass — keyboard起動、Tab/矢印で候補、確認/取消/確定、composition Enter/Escapeの抑止、結果照合ボタン。OS IME実機ではない。
- AC-I4: pass — 開いたheadingへのfocus、成功後dialog閉鎖と自然な同pane入力focus、close/別選択/認証失効に遅い応答が介入しないこと。
- AC-I5: pass — フォーム中のpaste/wheel/compositionでbrowser pane_input bytes増加0、閉鎖後の新しい入力とDOM echo。

成功済みRust4/Web184はUIの最小focus修正後に繰り返さず、共通restoring表示が変わるbrowser3件だけを対象にした。最新結果の実装/検証範囲は[acceptance-scope.md](acceptance-scope.md)。

## 最終レビュー修正の回帰選択
`web-pane-transfer-confirm-focus-red-v1`: exit1/0.592秒、grep先頭アンカーがPlaywrightのfileを含むfull titleに一致せずNo tests found。0件実行でありRED証拠に数えない。grepを適切な部分一致へ直して別labelで対象1件を実行する。製品source/binaryは不変更。

## 確認段階focusの修正前RED
`web-pane-transfer-confirm-focus-red-v2` exit1/12.281秒。元のcandidate-v2/source912df557の同じ配布binaryと同じ埋込Vueに対し、rootのfixtureへ追加したassertだけで対象browser1件を実行（途中の限定回帰検証であり正式受入ではない）。『戻る』focused期待に対し実際inactiveで1 failed。source修正前の生出力とsnapshot/screenshotを保全した。転載は末尾空白のみ除き、原本SHA/bytesはimmutableログのまま。

```text
$ pnpm --dir web exec playwright test --config playwright.config.ts web-pane-transfer.spec.ts --grep "keyboard cancellation"
Running 1 test using 1 worker

[1/1] tests/web-pane-transfer.spec.ts:21:1 › keyboard cancellation, isolated input and existing tab transfer
  1) tests/web-pane-transfer.spec.ts:21:1 › keyboard cancellation, isolated input and existing tab transfer

    Error: expect(locator).toBeFocused() failed

    Locator:  getByRole('dialog', { name: '別のタブへ移す', exact: true }).getByRole('button', { name: '戻る', exact: true })
    Expected: focused
    Received: inactive
    Timeout:  8000ms

    Call log:
      - Expect "toBeFocused" getByRole('dialog', { name: '別のタブへ移す', exact: true }).getByRole('button', { name: '戻る', exact: true }) with timeout 8000ms
      - waiting for getByRole('dialog', { name: '別のタブへ移す', exact: true }).getByRole('button', { name: '戻る', exact: true })
        20 × locator resolved to <button type="button" data-v-d69d7f08="" aria-disabled="false">戻る</button>
           - unexpected value "inactive"


      12 |  await expect(option).toHaveCount(1);const value=(await option.getAttribute('value'))!;
      13 |  if(keyboard){await tabTo(p,select);await p.keyboard.press('Home');const count=await select.locator('option').count();for(let i=0;i<count && await select.inputValue()!==value;i++)await p.keyboard.press('ArrowDown');await expect(select).toHaveValue(value);}else await select.selectOption(value);
    > 14 |  await tabTo(p,button(p,'確認へ'));await p.keyboard.press('Enter');await expect(button(p,'移す')).toBeVisible();await expect(button(p,'戻る')).toBeFocused();
         |                                                                                                                                         ^
      15 | }
      16 | async function targetTab(p:Page,s:Harness,workspace:string){const response=await p.request.post(s.url+'/api/v1/workspace-operations',{data:{op:'add_tab',workspace_id:workspace,cwd:s.project,shell:'/bin/cat'}});expect(response.status()).toBe(200);const result=await response.json();await expect(p.locator(`#tab-${result.tab_id}`)).toBeVisible();return result.tab_id as string;}
      17 | async function painted(p:Page,marker:string){await expect(input(p)).toBeFocused();await input(p).pressSequentially(marker);await input(p).press('Enter');await expect(output(p)).toContainText(marker);}
        at choose (/workspaces/sodashiitsu-rust/web/tests/web-pane-transfer.spec.ts:14:137)
        at /workspaces/sodashiitsu-rust/web/tests/web-pane-transfer.spec.ts:28:2

    attachment #1: screenshot (image/png) ──────────────────────────────────────────────────────────
    test-results/web-pane-transfer-keyboard-2cd02-t-and-existing-tab-transfer/test-failed-1.png
    ────────────────────────────────────────────────────────────────────────────────────────────────

    Error Context: test-results/web-pane-transfer-keyboard-2cd02-t-and-existing-tab-transfer/error-context.md


  1 failed
    tests/web-pane-transfer.spec.ts:21:1 › keyboard cancellation, isolated input and existing tab transfer
```

## 確認focus修正のビルド
`web-pane-transfer-confirm-focus-build-v1`: Vue build/typecheckはpass。続くdiff-checkがreview.md末尾の余分な空行でexit2（9.639秒）。文書末尾のみ整え、Web buildは繰り返さずdiff-checkだけを確認する。原本log/receipt保存済み。

## 正式browser R3（最終レビュー指摘の回帰）
- `web-pane-transfer-shipping-v4`: exit0/113.685秒、最終製品/fixture HEAD `feba707d4ba74a01dd17bb51a2aeecd3eb19c631`、固定candidate-v3 manifest。
- `web-pane-transfer-formal-v3`: exit0/8.625秒、対象keyboard case **1 passed**（6.5秒）。新規assert『戻る focused』を含み、同じcase内の取消後の再確認と成功後の自然PTYfocus/echoまで確認。repo外私有環境、実UID、root/WT同HEAD、fixed5 SHA/source不変/config復元を確認。
- 最新修正はconfirm段階のfocus watcherのみ。newtab保存・unknown/Verify/認証境界の制御は変えておらず、R2の2case証拠を継続。Rust/Webの成功済みunitも再実行・再加算しない。
- AC-I4の確認段階focus不足を閉じた。191 uniqueは同じ試験IDの再実行を加算しない。以下転載は末尾空白のみ除去、原本bytes/SHAはログに保持。

```text
smoke: 20261204-native-web-pane-transfer
$ cd /workspaces/sodashitsu-local-work-smoke-dec04 && SODA_SERVER_BIN=/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/web-pane-transfer-primary/candidate-v3/soda /home/asaomaro/.cache/node/corepack/v1/pnpm/12.10.1/pnpm-native --dir web exec playwright test --config playwright.config.ts web-pane-transfer.spec.ts --grep 'keyboard cancellation'
? Verifying lockfile against supply-chain policies (111 entries)...
Update available! 12.10.1 → 12.26.0.
Changelog: https://pnpm.io/v/12.26.0
To update, run: curl -fsSL https://get.pnpm.io/install.sh | sh -
✓ Lockfile passes supply-chain policies (111 entries in 1.1s)
Lockfile is up to date, resolution step is skipped
Already up to date
Error:   × installing dependencies
  ╰─▶ Failed to create directory at "/workspaces/sodashitsu-local-work-smoke-
      dec04/web/node_modules": workspace hoist directory is not a real
      directory

[WARN] The install that runs before scripts failed, so your node_modules may be out of sync with your lockfile. Set "verifyDepsBeforeRun: false" to skip this install.

Running 1 test using 1 worker

[1/1] tests/web-pane-transfer.spec.ts:21:1 › keyboard cancellation, isolated input and existing tab transfer
  1 passed (6.5s)
smoke: pass (exit 0)
formal: root/WT committed HEAD feba707d4ba74a01dd17bb51a2aeecd3eb19c631, fixed5 artifacts, product closure unchanged, config bytes/mode restored
```

## 着地直前検査
`web-pane-transfer-deliver-checks-v1`: exit0/0.427秒。migration-progress --check、前回JSON比較（同じ基準・重み170683/3080・67行・45完全・142/225で増分0）、aidev verify --strict、diff-checkを通過。最終独立R2の残指摘0、10AC/3task完了、review通算SHOULD1は修正済みとして保持。
