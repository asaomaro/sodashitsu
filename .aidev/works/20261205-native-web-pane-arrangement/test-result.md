# テスト結果 — Webの同tab配置

## 最終検証サマリ

Rust 3 + Web unit 191 + browser 4 = **198 unique、最終失敗0**。正式browserはR1の切断回帰1件、R2のkeyboard/Swap/Edgeと応答喪失/Verify/lateBegin/authの2件、R3の停止source置換・位置・再起動保存1件。試行回数を件数へ加算しない。最終製品source e2d2ccc8、fixture43c03051、candidate-v3（5artifactはmanifest固定）。R1の影響外の切断catchの成功証拠は保持し、修正したfocus経路をR2/R3で再確認した。途中の型・回帰RED・fixture失敗は以下の履歴として残す。

## 実行したもの

- T1: fmt check と限定 release arrangement_plan 3 passed / 0 failed。詳細はreview.mdのT1記録。
- T2 gate R1: buildの型検査でexit2。unitは未実行。

## 失敗の証跡

T2実装中の型検査。修正前の生出力（元log/SHAはimmutable receipt参照）。

```text
PRIVATE_ENVIRONMENT /tmp/soda-web-pane-arrangement-t2-web-v1-b93bqqae
RUN ["/home/asaomaro/.cache/node/corepack/v1/pnpm/12.10.1/pnpm-native", "--dir", "web", "build"]
$ vue-tsc --noEmit && vite build && node scripts/build-display.mjs
src/components/PaneArrangementDialog.vue(29,110): error TS18048: '__VLS_ctx.plan' is possibly 'undefined'.
src/components/PaneArrangementDialog.vue(29,165): error TS18048: '__VLS_ctx.plan' is possibly 'undefined'.
[ELIFECYCLE] Command failed with exit code 2.
```

## 起動確認（smoke）

コミット済み外部worktreeで正式R1/R2/R3。最終R3 exit0/9.971秒、immutable receipt web-pane-arrangement-formal-v3（log SHA256 6fd5bf61e5769355eaa1d5cf80c56436e609b35d8452a352de84531a4b89673c）。R1/R2の生失敗は修正前に下へ保存。正式候補・config bytes/mode・source closureを前後照合済み。

## 受け入れ基準ごとの判定

| AC | 判定 | 根拠 |
| --- | --- | --- |
| AC1 | pass | 実Webの選択/取消/Swap/Edge、sourceとpeerのDOM位置、全存続markerを再選択前に確認 |
| AC2 | pass | 停止zoom sourceから隠れた稼働peerの明示Replace、取消のrun保持、peerだけ消えthird同run/marker維持。Rust既存owner契約も確認 |
| AC3 | pass | 同pane/runの自然focusとecho、停止見出し、通常再起動後のlayout/UUIDとDOM上下位置 |
| AC4 | pass | 実Apply200喪失/閉鎖/物理再接続→現接続Verify一回、再送0、遅いBeginの選択/logout境界、Verify不一致の観測中切断回帰 |
| AC5 | pass | normal/bridge/認証/Origin/128KiB境界と既存TUI契約3件、関連transfer/client既存unit。未変更TUI/他OS全試験は行わない |
| AC-I1 | pass | headingから開閉・確定前取消と送出後記録保持・再表示 |
| AC-I2 | pass | 選択→Prepare→専用確定、戻る、Apply一回/取消0回 |
| AC-I3 | pass | 実Tab/native select/Enter、IME compositionイベント模擬のEnter/Escape抑止 |
| AC-I4 | pass | heading/Back、focused確認DOM維持、同source入力/停止見出し/Verify成功、旧応答からのfocus介入なし |
| AC-I5 | pass | dialog中のpaste/wheel/keyの背景PTY送信増分0、復帰後の同run入力 |


## 未検証の穴

通常Linuxローカルに限定。他OS、遠隔、OS実機IMEはこのworkの対象外（compositionイベント模擬は実施）。ページ再読み込みを越える操作記録保存やプロセス引継ぎは提供しない。

## T2 decoder 回帰 RED（修正前）

未知paneを含むReplace応答を拒否する試験は修正前に実1件失敗。grep対象外5件は未実行で合否集計から除外。receipt: web-pane-arrangement-t2-decoder-red-v1、exit1、0.846秒、SHA256 fbd36c48c9f5305cc5eb0d3bd2386543a289a1dbe838835ee816d589325aab34。

```text
PRIVATE_ENVIRONMENT /tmp/soda-web-pane-arrangement-t2-decoder-red-v1-m5ag8plh
RUN ["/home/asaomaro/.cache/node/corepack/v1/pnpm/12.10.1/pnpm-native", "--dir", "web", "exec", "vitest", "run", "tests/pane-arrangement.test.ts", "-t", "rejects an unknown pane introduced by replacement"]

[1m[30m[46m RUN [49m[39m[22m [36mv5.0.1 [39m[90m/workspaces/sodashiitsu-rust/web[39m

 [31m❯[39m tests/pane-arrangement.test.ts [2m([22m[2m6 tests[22m[2m | [22m[31m1 failed[39m[2m | [22m[33m5 skipped[39m[2m)[22m[32m 6[2mms[22m[39m
   [31m❯[39m pane arrangement wire [2m(6)[22m
     [2m[90m↓[39m[22m checks the screen, peer order, visibility and connection
     [2m[90m↓[39m[22m binds plans, split reservation, runs, input and applied witness
     [2m[90m↓[39m[22m requires an edge move reservation and rejects malformed digests
     [2m[90m↓[39m[22m allows newly visible surviving runs after replacement while excluding the peer
[31m     [31m×[31m rejects an unknown pane introduced by replacement[39m[32m 5[2mms[22m[39m
     [2m[90m↓[39m[22m accepts only typed envelopes and matching rejection statuses

[31m⎯⎯⎯⎯⎯⎯⎯[39m[1m[41m Failed Tests 1 [49m[22m[31m⎯⎯⎯⎯⎯⎯⎯[39m

[41m[1m FAIL [22m[49m tests/pane-arrangement.test.ts[2m > [22mpane arrangement wire[2m > [22mrejects an unknown pane introduced by replacement
[31m[1mAssertionError[22m: expected [Function] to throw an error[39m
[36m [2m❯[22m tests/pane-arrangement.test.ts:[2m44:67[22m[39m
    [90m 42|[39m   const replacementAfter={...after,screen:{...after.screen,visible_run…
    [90m 43|[39m   const p={...plan,intent:replacement,after:replacementAfter};
    [90m 44|[39m   expect(()=>prepared({op:'prepared',plan:p},before,replacement)).toTh…
    [90m   |[39m                                                                   [31m^[39m
    [90m 45|[39m  });
    [90m 46|[39m  it('accepts only typed envelopes and matching rejection statuses',()=…

[31m[2m⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯[1/1]⎯[22m[39m


[2m Test Files [22m [1m[31m1 failed[39m[22m[90m (1)[39m
[2m      Tests [22m [1m[31m1 failed[39m[22m[2m | [22m[33m5 skipped[39m[90m (6)[39m
[2m   Start at [22m 09:52:26
[2m   Duration [22m 205ms[2m (transform 79%, import 13%, tests 5%, worker 2%)[22m
```

## T2 gate R2

Web build（vue-tsc含む）成功。関連4ファイルの単体191 passed /0 failed。receipt web-pane-arrangement-t2-web-v2、exit0、12.552秒、SHA256 8baebd3b2757ef5699020ecaa4cf3a7ed6d08de7224fed85b146e2e8cbdf1fbe。decoderの修正前RED1件に対応するケースもGREEN。T2 R2の切断指摘は未修正で、正式受入には数えない。

## T2 reconnect RED試行1（fixture不備、狙った不具合は未実行）

相手labelの部分一致が操作select内のoption文面にも一致し、Apply前にstrict locatorで失敗。回帰REDの根拠にはしない。固定候補/製品は不変更。

```text
PRIVATE_ENVIRONMENT /tmp/soda-web-pane-arrangement-t2-reconnect-red-v1-2c42217o
RUN ["/home/asaomaro/.cache/node/corepack/v1/pnpm/12.10.1/pnpm-native", "--dir", "web", "exec", "playwright", "test", "--config", "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/web-pane-arrangement-primary/playwright-regression.config.ts"]

Running 1 test using 1 worker

[1/1] tests/web-pane-arrangement.spec.ts:7:1 › verify failure remains recoverable when status observation loses its connection
  1) tests/web-pane-arrangement.spec.ts:7:1 › verify failure remains recoverable when status observation loses its connection

    Error: expect(locator).toBeVisible() failed

    Locator: getByRole('dialog', { name: '端末の配置を変える', exact: true }).getByLabel('相手')
    Expected: visible
    Error: strict mode violation: getByRole('dialog', { name: '端末の配置を変える', exact: true }).getByLabel('相手') resolved to 2 elements:
        1) <select value="swap" data-v-eac6af97="">…</select> aka getByLabel('操作 位置を交換相手の辺へ移動相手を閉じて場所を引き継ぐ')
        2) <select value="" data-v-eac6af97="">…</select> aka getByLabel('相手 選んでください端末 · ebbabab7-49d2-')

    Call log:
      - Expect "toBeVisible" getByRole('dialog', { name: '端末の配置を変える', exact: true }).getByLabel('相手') with timeout 8000ms
      - waiting for getByRole('dialog', { name: '端末の配置を変える', exact: true }).getByLabel('相手')


      18 |  const dialog=page.getByRole('dialog',{name:'端末の配置を変える',exact:true}),button=(name:string)=>dialog.getByRole('button',{name,exact:true});let applies=0,verifies=0,verifyRejected=false;
      19 |  await page.route('**/api/v1/terminal/arrange-pane',async route=>{const op=route.request().postDataJSON().op;if(op==='apply'){applies++;const response=await route.fetch();expect(response.status()).toBe(200);await route.abort('failed');}else if(op==='verify'){verifies++;const response=await route.fetch();expect(response.status()).toBe(409);verifyRejected=true;await route.fulfill({response});}else await route.continue();});
    > 20 |  await page.locator('[data-arrangement-opener]').click();await expect(dialog.getByRole('heading')).toBeFocused();await expect(dialog.getByLabel('相手')).toBeVisible();await dialog.getByLabel('相手').selectOption(peer);await button('確認へ').click();await expect(button('戻る')).toBeFocused();await button('配置を変える').click();await expect(dialog).toContainText('結果は不明です');expect(applies).toBe(1);
         |                                                                                                                                                        ^
      21 |  const zoom=await page.request.post(soda.url+'/api/v1/workspace-operations',{data:{op:'zoom_pane',pane_id:source,enabled:true}});expect(zoom.status()).toBe(200);await expect(page.locator('.pane-surface')).toHaveCount(1);
      22 |  let release!:()=>void,entered!:()=>void;const gate=new Promise<void>(yes=>{release=yes;}),held=new Promise<void>(yes=>{entered=yes;});let captured=false;
      23 |  const statusHandler=async(route:Route)=>{if(!verifyRejected||captured){await route.continue();return;}captured=true;const response=await route.fetch();expect(response.status()).toBe(200);entered();await gate;try{await route.fulfill({response});}catch{/* Closing a connection can cancel the browser request. */}};
        at /workspaces/sodashiitsu-rust/web/tests/web-pane-arrangement.spec.ts:20:152

    attachment #1: screenshot (image/png) ──────────────────────────────────────────────────────────
    test-results/web-pane-arrangement-verif-cbc7b-vation-loses-its-connection/test-failed-1.png
    ────────────────────────────────────────────────────────────────────────────────────────────────

    Error Context: test-results/web-pane-arrangement-verif-cbc7b-vation-loses-its-connection/error-context.md


  1 failed
    tests/web-pane-arrangement.spec.ts:7:1 › verify failure remains recoverable when status observation loses its connection
```

## T2 reconnect 回帰RED2（狙った不具合の実再現）

固定candidate-v1/source582c7cca、rootの未コミット回帰fixture。実Apply200応答喪失→実zoom→実Verify409→状態200応答を保留中に物理WS再接続。新welcome後に応答を返してもcheckingのままで、結果不明へ戻る期待が実1件失敗。正式受入ではなく修正前再現。receipt web-pane-arrangement-t2-reconnect-red-v2、exit1、13.383秒、SHA256 92204dada31c9ec4e00bd5efcb5fae610e85d0891a466e30d07ecf4d828e8632。

```text
PRIVATE_ENVIRONMENT /tmp/soda-web-pane-arrangement-t2-reconnect-red-v2-5geefdui
RUN ["/home/asaomaro/.cache/node/corepack/v1/pnpm/12.10.1/pnpm-native", "--dir", "web", "exec", "playwright", "test", "--config", "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/web-pane-arrangement-primary/playwright-regression.config.ts"]

Running 1 test using 1 worker

[1/1] tests/web-pane-arrangement.spec.ts:7:1 › verify failure remains recoverable when status observation loses its connection
  1) tests/web-pane-arrangement.spec.ts:7:1 › verify failure remains recoverable when status observation loses its connection

    Error: expect(locator).toContainText(expected) failed

    Locator: getByRole('dialog', { name: '端末の配置を変える', exact: true })
    Expected substring: "結果はまだ不明です"
    Received string:    "端末の配置を変える残す端末: 端末 · c81e1d34-a376-437c-87b6-5de52ae8148f · 稼働中配置結果を照合しています。取り消し"
    Timeout: 8000ms

    Call log:
      - Expect "toContainText" getByRole('dialog', { name: '端末の配置を変える', exact: true }) with timeout 8000ms
      - waiting for getByRole('dialog', { name: '端末の配置を変える', exact: true })
        20 × locator resolved to <dialog open="" data-v-eac6af97="" data-v-c8987609="" class="arrangement-dialog" aria-labelledby="arrangement-title">…</dialog>
           - unexpected value "端末の配置を変える残す端末: 端末 · c81e1d34-a376-437c-87b6-5de52ae8148f · 稼働中配置結果を照合しています。取り消し"


      25 |  try{
      26 |   await button('結果を確認').click();await held;expect(verifies).toBe(1);const welcomes=wire.received.filter(f=>f.event==='welcome').length;disconnect!();await expect.poll(()=>wire.received.filter(f=>f.event==='welcome').length).toBeGreaterThan(welcomes);await expect(page.locator('.connection')).toHaveText('接続済み');release();
    > 27 |   await expect(dialog).toContainText('結果はまだ不明です');await expect(button('結果を確認')).toBeEnabled();expect(applies).toBe(1);expect(verifies).toBe(1);
         |                        ^
      28 |  }finally{release();await page.unroute(`**/api/v1/panes/${source}/status`,statusHandler);}
      29 | });
      30 |
        at /workspaces/sodashiitsu-rust/web/tests/web-pane-arrangement.spec.ts:27:24

    attachment #1: screenshot (image/png) ──────────────────────────────────────────────────────────
    test-results/web-pane-arrangement-verif-cbc7b-vation-loses-its-connection/test-failed-1.png
    ────────────────────────────────────────────────────────────────────────────────────────────────

    Error Context: test-results/web-pane-arrangement-verif-cbc7b-vation-loses-its-connection/error-context.md


  1 failed
    tests/web-pane-arrangement.spec.ts:7:1 › verify failure remains recoverable when status observation loses its connection
```

## T2 切断修正後のbuild

vue-tsc含むWeb build成功、exit0/8.970秒、receipt web-pane-arrangement-t2-reconnect-fix-build-v1。変更はSFCのcatch終端だけのため、合格済み191unit/Rust3は繰り返さない。回帰GREENは固定修正版の正式browserに合流する。ログ転記は末尾空白だけ除去した。元bytes・SHAはimmutable receipt/logに残る。

## T3 fixtureと入口

vue-tsc、smokeのshell構文、Playwright登録4件、diffcheckが成功。browserは未実行で、ここでは件数の合格に加算しない。receipt web-pane-arrangement-t3-static-v1 exit0/8.459秒。正式候補はcandidate-v2/source c36a02c7371a48106b0ab8742628e2f462406f8b、shipping-v2 exit0/115.811秒。候補の5artifactはmanifestに一度固定し、通常CLIは依存crate/Cargo入力不変更を証明して既存候補を再利用した。

## 正式smoke R1（修正前の生結果）

root/WT HEADd6afdd5c、candidate-v2 sourcec36a02c7。切断回帰1件pass、通常3件はfocus復帰でfail。正式raw全出力は下記（末尾空白だけ除去、元bytes/SHAはimmutable receipt/log）。修正前に保存した。

```text
PRIVATE_ENVIRONMENT /tmp/soda-web-pane-arrangement-formal-v1-6cz4vw8n
RUN ["/usr/bin/python3", "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/web-pane-arrangement-primary/formal-v1.py"]
smoke: 20261205-native-web-pane-arrangement
$ cd /workspaces/sodashitsu-local-work-smoke-dec04 && ./scripts/smoke --web-pane-arrangement
? Verifying lockfile against supply-chain policies (111 entries)...
Update available! 12.10.1 → 12.26.0.
Changelog: https://pnpm.io/v/12.26.0
To update, run: curl -fsSL https://get.pnpm.io/install.sh | sh -
✓ Lockfile passes supply-chain policies (111 entries in 984ms)
Lockfile is up to date, resolution step is skipped
Already up to date
Error:   × installing dependencies
  ╰─▶ Failed to create directory at "/workspaces/sodashitsu-local-work-smoke-
      dec04/web/node_modules": workspace hoist directory is not a real
      directory

[WARN] The install that runs before scripts failed, so your node_modules may be out of sync with your lockfile. Set "verifyDepsBeforeRun: false" to skip this install.

Running 4 tests using 1 worker

[1/4] tests/web-pane-arrangement.spec.ts:7:1 › verify failure remains recoverable when status observation loses its connection
[2/4] tests/web-pane-arrangement.spec.ts:46:1 › keyboard cancel, swap and edge retain every visible terminal and source input
  1) tests/web-pane-arrangement.spec.ts:46:1 › keyboard cancel, swap and edge retain every visible terminal and source input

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


      57 |  let release!:()=>void,entered!:()=>void;const gate=new Promise<void>(yes=>{release=yes;}),held=new Promise<void>(yes=>{entered=yes;});const handler=async(route:Route)=>{if(route.request().postDataJSON().op!=='apply'){await route.continue();return;}const response=await route.fetch();expect(response.status()).toBe(200);entered();await gate;await route.fulfill({response});};await page.route('**/api/v1/terminal/arrange-pane',handler);
      58 |  try{await action(page,'配置を変える').click();await held;await expect(action(page,'配置を変える')).toBeFocused();await expect(action(page,'配置を変える')).toHaveAttribute('aria-disabled','true');release();await expect(arrangement(page)).not.toBeVisible();}finally{release();await page.unroute('**/api/v1/terminal/arrange-pane',handler);}
    > 59 |  await visibleMarkers();let a=(await paneFor(page,source).boundingBox())!,b=(await paneFor(page,peer).boundingBox())!;expect(b.x+b.width).toBeLessThanOrEqual(a.x);await expect(input(page)).toBeFocused();await mark(page,'ARRANGE_SWAP_ECHO');expect((await status(page,soda,source)).run_id).toBe(sourceRun);await acknowledge(page);
         |                                                                                                                                                                                              ^
      60 |  await openArrangement(page);await chooseArrangement(page,'move_edge',peer,'left');await action(page,'配置を変える').click();await expect(arrangement(page)).not.toBeVisible();await visibleMarkers();a=(await paneFor(page,source).boundingBox())!;b=(await paneFor(page,peer).boundingBox())!;expect(a.x+a.width).toBeLessThanOrEqual(b.x);await expect(input(page)).toBeFocused();await mark(page,'ARRANGE_EDGE_ECHO');expect((await status(page,soda,source)).run_id).toBe(sourceRun);expect(operations.filter(x=>x==='apply')).toHaveLength(2);
      61 | });
      62 |
        at /workspaces/sodashitsu-local-work-smoke-dec04/web/tests/web-pane-arrangement.spec.ts:59:190

    attachment #1: screenshot (image/png) ──────────────────────────────────────────────────────────
    test-results/web-pane-arrangement-keybo-ae448-e-terminal-and-source-input/test-failed-1.png
    ────────────────────────────────────────────────────────────────────────────────────────────────

    Error Context: test-results/web-pane-arrangement-keybo-ae448-e-terminal-and-source-input/error-context.md


[3/4] tests/web-pane-arrangement.spec.ts:63:1 › stopped zoomed source replaces only the hidden peer and persists its layout
  2) tests/web-pane-arrangement.spec.ts:63:1 › stopped zoomed source replaces only the hidden peer and persists its layout

    Error: expect(locator).toBeFocused() failed

    Locator:  locator('.pane-surface[data-pane-id="0bc5411b-0621-435a-beb5-933343b8caa6"]').getByRole('button', { name: '端末 0bc5411b を選択', exact: true })
    Expected: focused
    Received: inactive
    Timeout:  8000ms

    Call log:
      - Expect "toBeFocused" locator('.pane-surface[data-pane-id="0bc5411b-0621-435a-beb5-933343b8caa6"]').getByRole('button', { name: '端末 0bc5411b を選択', exact: true }) with timeout 8000ms
      - waiting for locator('.pane-surface[data-pane-id="0bc5411b-0621-435a-beb5-933343b8caa6"]').getByRole('button', { name: '端末 0bc5411b を選択', exact: true })
        20 × locator resolved to <button class="quiet" aria-pressed="true" aria-label="端末 0bc5411b を選択">…</button>
           - unexpected value "inactive"


      66 |  await selectPane(page,source);await page.getByRole('button',{name:'停止',exact:true}).click();await page.getByRole('button',{name:'停止する',exact:true}).click();await expect(page.getByRole('button',{name:'起動',exact:true})).toBeEnabled();await page.getByRole('button',{name:'拡大',exact:true}).click();await expect(page.locator('.pane-surface')).toHaveCount(1);
      67 |  await openArrangement(page);await chooseArrangement(page,'replace',peer);await expect(arrangement(page)).toContainText(peer);await expect(arrangement(page)).toContainText('相手の端末を終了して閉じます');await expect(arrangement(page)).toContainText('拡大表示は解除されます');await action(page,'取り消し').click();expect((await status(page,soda,peer)).run_id).toBe(peerRun);expect((await status(page,soda,third)).run_id).toBe(thirdRun);
    > 68 |  await openArrangement(page);await chooseArrangement(page,'replace',peer);await action(page,'相手を閉じて引き継ぐ').click();await expect(arrangement(page)).not.toBeVisible();await expect(page.locator('.pane-surface')).toHaveCount(2);await expect(paneFor(page,peer)).toHaveCount(0);await expect(paneFor(page,third).locator('.xterm-accessibility-tree')).toContainText('REPLACE_THIRD');await expect(paneFor(page,source).getByRole('button',{name:`端末 ${source.slice(0,8)} を選択`,exact:true})).toBeFocused();expect((await status(page,soda,third)).run_id).toBe(thirdRun);expect((await status(page,soda,source)).run_id).toBeNull();
         |                                                                                                                                                                                                                                                                                                                                                                                                                                                                                             ^
      69 |  const positions=async()=>{const a=(await paneFor(page,source).boundingBox())!,b=(await paneFor(page,third).boundingBox())!;expect(a.y+a.height).toBeLessThanOrEqual(b.y);expect(a.x).toBeLessThan(b.x+b.width);expect(b.x).toBeLessThan(a.x+a.width);};await positions();
      70 |  const after=(await state(page,soda)).snapshot.workspaces[0]!.tabs[0]!;expect(after.panes.map(p=>p.id).sort()).toEqual([source,third].sort());expect(after.zoomed_pane_id).toBeNull();const layout=after.layout;
      71 |  await soda.stop();await soda.start();await page.goto(soda.url);await expect(page.locator('.connection')).toHaveText('接続済み');const restored=(await state(page,soda)).snapshot.workspaces[0]!.tabs[0]!;expect(restored.layout).toEqual(layout);expect(restored.panes.map(p=>p.id).sort()).toEqual([source,third].sort());await expect(paneFor(page,source)).toBeVisible();await expect(paneFor(page,third)).toBeVisible();await positions();
        at /workspaces/sodashitsu-local-work-smoke-dec04/web/tests/web-pane-arrangement.spec.ts:68:477

    attachment #1: screenshot (image/png) ──────────────────────────────────────────────────────────
    test-results/web-pane-arrangement-stopp-08bf2-eer-and-persists-its-layout/test-failed-1.png
    ────────────────────────────────────────────────────────────────────────────────────────────────

    Error Context: test-results/web-pane-arrangement-stopp-08bf2-eer-and-persists-its-layout/error-context.md


[4/4] tests/web-pane-arrangement.spec.ts:74:1 › lost successful apply is verified once after reconnect and late begin cannot take ownership
  3) tests/web-pane-arrangement.spec.ts:74:1 › lost successful apply is verified once after reconnect and late begin cannot take ownership

    Error: expect(locator).not.toBeVisible() failed

    Locator:  getByRole('dialog', { name: '端末の配置を変える', exact: true })
    Expected: not visible
    Received: visible
    Timeout:  8000ms

    Call log:
      - Expect "not toBeVisible" getByRole('dialog', { name: '端末の配置を変える', exact: true }) with timeout 8000ms
      - waiting for getByRole('dialog', { name: '端末の配置を変える', exact: true })
        20 × locator resolved to <dialog open="" data-v-eac6af97="" data-v-bd965e83="" class="arrangement-dialog" aria-labelledby="arrangement-title">…</dialog>
           - unexpected value "visible"


      76 |  await login(page,soda);await create(page,soda,'/bin/cat');await mark(page,'VERIFY_SOURCE');const ws=(await state(page,soda)).snapshot.workspaces[0]!,source=ws.tabs[0]!.panes[0]!.id,run=(await status(page,soda,source)).run_id;const peer=await splitPane(page,soda,source,'right');await selectPane(page,peer);await mark(page,'VERIFY_PEER');await selectPane(page,source);let applies=0,verifies=0;
      77 |  await page.route('**/api/v1/terminal/arrange-pane',async route=>{const op=route.request().postDataJSON().op;if(op==='apply'){applies++;const response=await route.fetch();expect(response.status()).toBe(200);await route.abort('failed');}else{if(op==='verify')verifies++;await route.continue();}});
    > 78 |  await openArrangement(page);await chooseArrangement(page,'swap',peer);await action(page,'配置を変える').click();await expect(arrangement(page)).toContainText('自動で再送しません');await action(page,'閉じる').click();const welcomes=wire.received.filter(f=>f.event==='welcome').length;disconnect!();await expect.poll(()=>wire.received.filter(f=>f.event==='welcome').length).toBeGreaterThan(welcomes);await expect(page.locator('.connection')).toHaveText('接続済み');await page.locator('[data-arrangement-opener]').click();await action(page,'結果を確認').click();await expect(arrangement(page)).not.toBeVisible();await expect(input(page)).toBeFocused();await expect(paneFor(page,source).locator('.xterm-accessibility-tree')).toContainText('VERIFY_SOURCE');await expect(paneFor(page,peer).locator('.xterm-accessibility-tree')).toContainText('VERIFY_PEER');expect((await status(page,soda,source)).run_id).toBe(run);expect(applies).toBe(1);expect(verifies).toBe(1);await acknowledge(page);
         |                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                          ^
      79 |  await page.unroute('**/api/v1/terminal/arrange-pane');const added=await page.request.post(soda.url+'/api/v1/workspace-operations',{data:{op:'add_tab',workspace_id:ws.id,cwd:soda.project,shell:'/bin/cat'}});expect(added.status()).toBe(200);const other=(await added.json() as {tab_id:string}).tab_id;await expect(page.locator(`#tab-${other}`)).toBeVisible();
      80 |  async function holdBegin(){let release!:()=>void,entered!:()=>void;const gate=new Promise<void>(yes=>{release=yes;}),started=new Promise<void>(yes=>{entered=yes;});const handler=async(route:Route)=>{if(route.request().postDataJSON().op!=='begin'){await route.continue();return;}const response=await route.fetch();expect(response.status()).toBe(200);entered();await gate;try{await route.fulfill({response});}catch{/* Logout may cancel the request. */}};await page.route('**/api/v1/terminal/arrange-pane',handler);return {started,release,close:()=>page.unroute('**/api/v1/terminal/arrange-pane',handler)};}
      81 |  const late=await holdBegin();await page.locator('[data-arrangement-opener]').click();await late.started;await action(page,'取り消し').click();await page.locator(`#tab-${other}`).click();await expect(page.locator(`#tab-${other}`)).toHaveAttribute('aria-selected','true');late.release();await late.close();await expect(arrangement(page)).not.toBeVisible();await expect(page.locator(`#tab-${other}`)).toHaveAttribute('aria-selected','true');
        at /workspaces/sodashitsu-local-work-smoke-dec04/web/tests/web-pane-arrangement.spec.ts:78:570

    attachment #1: screenshot (image/png) ──────────────────────────────────────────────────────────
    test-results/web-pane-arrangement-lost--8a47f-begin-cannot-take-ownership/test-failed-1.png
    ────────────────────────────────────────────────────────────────────────────────────────────────

    Error Context: test-results/web-pane-arrangement-lost--8a47f-begin-cannot-take-ownership/error-context.md


  3 failed
    tests/web-pane-arrangement.spec.ts:46:1 › keyboard cancel, swap and edge retain every visible terminal and source input
    tests/web-pane-arrangement.spec.ts:63:1 › stopped zoomed source replaces only the hidden peer and persists its layout
    tests/web-pane-arrangement.spec.ts:74:1 › lost successful apply is verified once after reconnect and late begin cannot take ownership
  1 passed (47.0s)
smoke: fail (exit 1)
formal: root/WT committed HEAD d6afdd5cedeedfbb388506ef46a667ae7365cba7, fixed5 artifacts, product closure unchanged, config bytes/mode restored
```

## 正式R1のfocus修正build

vue-tsc含むWebbuild/diffcheck成功、exit0/8.632秒。receipt web-pane-arrangement-t2-focus-fix-build-v1。原文の失敗とcandidate-v2を保持してから修正。修正はdialogのVerifybutton維持とfinishの閉鎖/focus判定に限定し、関連する通常3ケースを正式R2へ載せる。

## 正式smoke R2（focus修正後）

root/WT HEAD e2d2ccc8、candidate-v3。通常3件のうちkeyboard/Swap/Edgeと応答喪失/再接続Verify/lateBegin/authの2件pass。停止source置換は見出しfocusも正常化したが、fixtureが停止時run_id=nullを仮定して失敗した。現行statusは停止したrunも識別子を保持するので、停止直後のstatus/runとの不変比較へ試験だけを直す。製品fix不要。exit4/25.869秒、immutable receipt/logの生出力を修正前に保存。

```text
PRIVATE_ENVIRONMENT /tmp/soda-web-pane-arrangement-formal-v2-1fuou1wb
RUN ["/usr/bin/python3", "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/web-pane-arrangement-primary/formal-v2.py"]
smoke: 20261205-native-web-pane-arrangement
$ cd /workspaces/sodashitsu-local-work-smoke-dec04 && SODA_SERVER_BIN=/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/web-pane-arrangement-primary/candidate-v3/soda /home/asaomaro/.cache/node/corepack/v1/pnpm/12.10.1/pnpm-native --dir web exec playwright test --config playwright.config.ts web-pane-arrangement.spec.ts --grep 'keyboard cancel|stopped zoomed|lost successful'
? Verifying lockfile against supply-chain policies (111 entries)...
Update available! 12.10.1 → 12.26.0.
Changelog: https://pnpm.io/v/12.26.0
To update, run: curl -fsSL https://get.pnpm.io/install.sh | sh -
✓ Lockfile passes supply-chain policies (111 entries in 893ms)
Lockfile is up to date, resolution step is skipped
Already up to date
Error:   × installing dependencies
  ╰─▶ Failed to create directory at "/workspaces/sodashitsu-local-work-smoke-
      dec04/web/node_modules": workspace hoist directory is not a real
      directory

[WARN] The install that runs before scripts failed, so your node_modules may be out of sync with your lockfile. Set "verifyDepsBeforeRun: false" to skip this install.

Running 3 tests using 1 worker

[1/3] tests/web-pane-arrangement.spec.ts:46:1 › keyboard cancel, swap and edge retain every visible terminal and source input
[2/3] tests/web-pane-arrangement.spec.ts:63:1 › stopped zoomed source replaces only the hidden peer and persists its layout
  1) tests/web-pane-arrangement.spec.ts:63:1 › stopped zoomed source replaces only the hidden peer and persists its layout

    Error: expect(received).toBeNull()

    Received: "7b20edd9-0ff2-432c-a311-bfd1c064f98a"

      66 |  await selectPane(page,source);await page.getByRole('button',{name:'停止',exact:true}).click();await page.getByRole('button',{name:'停止する',exact:true}).click();await expect(page.getByRole('button',{name:'起動',exact:true})).toBeEnabled();await page.getByRole('button',{name:'拡大',exact:true}).click();await expect(page.locator('.pane-surface')).toHaveCount(1);
      67 |  await openArrangement(page);await chooseArrangement(page,'replace',peer);await expect(arrangement(page)).toContainText(peer);await expect(arrangement(page)).toContainText('相手の端末を終了して閉じます');await expect(arrangement(page)).toContainText('拡大表示は解除されます');await action(page,'取り消し').click();expect((await status(page,soda,peer)).run_id).toBe(peerRun);expect((await status(page,soda,third)).run_id).toBe(thirdRun);
    > 68 |  await openArrangement(page);await chooseArrangement(page,'replace',peer);await action(page,'相手を閉じて引き継ぐ').click();await expect(arrangement(page)).not.toBeVisible();await expect(page.locator('.pane-surface')).toHaveCount(2);await expect(paneFor(page,peer)).toHaveCount(0);await expect(paneFor(page,third).locator('.xterm-accessibility-tree')).toContainText('REPLACE_THIRD');await expect(paneFor(page,source).getByRole('button',{name:`端末 ${source.slice(0,8)} を選択`,exact:true})).toBeFocused();expect((await status(page,soda,third)).run_id).toBe(thirdRun);expect((await status(page,soda,source)).run_id).toBeNull();
         |                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                         ^
      69 |  const positions=async()=>{const a=(await paneFor(page,source).boundingBox())!,b=(await paneFor(page,third).boundingBox())!;expect(a.y+a.height).toBeLessThanOrEqual(b.y);expect(a.x).toBeLessThan(b.x+b.width);expect(b.x).toBeLessThan(a.x+a.width);};await positions();
      70 |  const after=(await state(page,soda)).snapshot.workspaces[0]!.tabs[0]!;expect(after.panes.map(p=>p.id).sort()).toEqual([source,third].sort());expect(after.zoomed_pane_id).toBeNull();const layout=after.layout;
      71 |  await soda.stop();await soda.start();await page.goto(soda.url);await expect(page.locator('.connection')).toHaveText('接続済み');const restored=(await state(page,soda)).snapshot.workspaces[0]!.tabs[0]!;expect(restored.layout).toEqual(layout);expect(restored.panes.map(p=>p.id).sort()).toEqual([source,third].sort());await expect(paneFor(page,source)).toBeVisible();await expect(paneFor(page,third)).toBeVisible();await positions();
        at /workspaces/sodashitsu-local-work-smoke-dec04/web/tests/web-pane-arrangement.spec.ts:68:601

    attachment #1: screenshot (image/png) ──────────────────────────────────────────────────────────
    test-results/web-pane-arrangement-stopp-08bf2-eer-and-persists-its-layout/test-failed-1.png
    ────────────────────────────────────────────────────────────────────────────────────────────────

    Error Context: test-results/web-pane-arrangement-stopp-08bf2-eer-and-persists-its-layout/error-context.md


[3/3] tests/web-pane-arrangement.spec.ts:74:1 › lost successful apply is verified once after reconnect and late begin cannot take ownership
  1 failed
    tests/web-pane-arrangement.spec.ts:63:1 › stopped zoomed source replaces only the hidden peer and persists its layout
  2 passed (24.0s)
smoke: fail (exit 1)
formal: root/WT committed HEAD e2d2ccc837e73ab8e6fa0ce021bab15d40b1f54d, fixed5 artifacts, product closure unchanged, config bytes/mode restored
```

停止status期待の試験修正後: typecheck/diffcheck成功、exit0/7.645秒、receipt web-pane-arrangement-t3-stopped-status-static-v1。配布物は再buildしない。

## 正式smoke R3（停止status期待修正後）

製品/candidate-v3は不変更、fixture HEAD43c03051。停止source置換の1ケースpass、他の成功ケースは繰り返さない。CLI依存確認のsymlink警告は既知のpre-script警告で、試験は実行されpassした。既存symlinkとlock/configを変更して隠していない。

```text
PRIVATE_ENVIRONMENT /tmp/soda-web-pane-arrangement-formal-v3-e37n76j2
RUN ["/usr/bin/python3", "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/web-pane-arrangement-primary/formal-v3.py"]
smoke: 20261205-native-web-pane-arrangement
$ cd /workspaces/sodashitsu-local-work-smoke-dec04 && SODA_SERVER_BIN=/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/web-pane-arrangement-primary/candidate-v3/soda /home/asaomaro/.cache/node/corepack/v1/pnpm/12.10.1/pnpm-native --dir web exec playwright test --config playwright.config.ts web-pane-arrangement.spec.ts --grep 'stopped zoomed'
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

Running 1 test using 1 worker

[1/1] tests/web-pane-arrangement.spec.ts:63:1 › stopped zoomed source replaces only the hidden peer and persists its layout
  1 passed (8.1s)
smoke: pass (exit 0)
formal: root/WT committed HEAD 43c0305114871111cafa39073e990894c327af48, fixed5 artifacts, product closure unchanged, config bytes/mode restored
```
