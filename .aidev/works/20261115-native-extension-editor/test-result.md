# 検証記録（coding中）: 登録編集Vue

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
正式test工程でcommitted外部worktreeの全18入口/全browserを検証する。T1のunit/build成功だけで画面の起動やleaf全体を合格にしない。

## 未検証の穴
T2 editor/実browser/入力・focus/結果観測、T3文書・全体回帰・外部smoke/fresh finalは未完了。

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
