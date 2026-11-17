# 検証記録

## T1 SDK
Rust新規値3＋実transport1、Node新規5。scoped件数は全suiteへ含まれ、再実行を加算しない。Node -0 findingはstrict送信前拒否へ修正。4つの単一保護負対照を実行、named failureとexact bytes/SHA復元を確認。負対照driverの-0診断期待が狭すぎたためassertしたが、製品テストは実callが1となるassertで正しく失敗し、finallyで復元済み。rawを確認して記録し直した。

### t1-negative-node-negative-epoch.log

```text
✖ exact BigIntStats and negative subsecond epochs (0.98454ms)
ℹ tests 1
ℹ suites 0
ℹ pass 0
ℹ fail 1
ℹ cancelled 0
ℹ skipped 0
ℹ todo 0
ℹ duration_ms 81.211657

✖ failing tests:

test at packages/extension-sdk/tests/artifacts.test.mjs:11:1
✖ exact BigIntStats and negative subsecond epochs (0.98454ms)
  Error [SdkError]: extension SDK: InvalidInput
      at fail (file:///workspaces/sodashiitsu-rust/packages/extension-sdk/src/error.mjs:18:45)
      at validateStamp (file:///workspaces/sodashiitsu-rust/packages/extension-sdk/src/artifact.mjs:15:89)
      at artifactStamp (file:///workspaces/sodashiitsu-rust/packages/extension-sdk/src/artifact.mjs:22:9)
      at TestContext.<anonymous> (file:///workspaces/sodashiitsu-rust/packages/extension-sdk/tests/artifacts.test.mjs:12:19)
      at Test.runInAsyncScope (node:async_hooks:226:14)
      at Test.run (node:internal/test_runner/test:1402:25)
      at Test.start (node:internal/test_runner/test:1262:17)
      at startSubtestAfterBootstrap (node:internal/test_runner/harness:387:17)
```

### t1-negative-node-negative-zero.log

```text
✖ invalid selection is rejected before transport and getters are not evaluated (4.249077ms)
ℹ tests 1
ℹ suites 0
ℹ pass 0
ℹ fail 1
ℹ cancelled 0
ℹ skipped 0
ℹ todo 0
ℹ duration_ms 62.340396

✖ failing tests:

test at packages/extension-sdk/tests/artifacts.test.mjs:26:1
✖ invalid selection is rejected before transport and getters are not evaluated (4.249077ms)
  AssertionError [ERR_ASSERTION]: Expected values to be strictly equal:
  
  1 !== 0
  
      at TestContext.<anonymous> (file:///workspaces/sodashiitsu-rust/packages/extension-sdk/tests/artifacts.test.mjs:31:79)
      at async Test.run (node:internal/test_runner/test:1409:7)
      at async startSubtestAfterBootstrap (node:internal/test_runner/harness:387:3) {
    generatedMessage: true,
    code: 'ERR_ASSERTION',
    actual: 1,
    expected: 0,
    operator: 'strictEqual',
    diff: 'simple'
  }
```

### t1-negative-node-path.log

```text
✖ strict reference rejects changed path lifetime and additional fields (3.853481ms)
ℹ tests 1
ℹ suites 0
ℹ pass 0
ℹ fail 1
ℹ cancelled 0
ℹ skipped 0
ℹ todo 0
ℹ duration_ms 107.691382

✖ failing tests:

test at packages/extension-sdk/tests/artifacts.test.mjs:33:1
✖ strict reference rejects changed path lifetime and additional fields (3.853481ms)
  AssertionError [ERR_ASSERTION]: Missing expected rejection.
      at async TestContext.<anonymous> (file:///workspaces/sodashiitsu-rust/packages/extension-sdk/tests/artifacts.test.mjs:35:3)
      at async Test.run (node:internal/test_runner/test:1409:7)
      at async startSubtestAfterBootstrap (node:internal/test_runner/harness:387:3) {
    generatedMessage: false,
    code: 'ERR_ASSERTION',
    actual: undefined,
    expected: { kind: 'Protocol' },
    operator: 'rejects',
    diff: 'simple'
  }
```

### t1-negative-rust-path.log

```text
   Compiling sodashitsu-extension-sdk v0.1.0 (/workspaces/sodashiitsu-rust/crates/extension-sdk)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 1.28s
     Running tests/artifacts.rs (target/debug/build/sodashitsu-extension-sdk/ead2809f5efc1bad/out/artifacts-ead2809f5efc1bad)

running 1 test
test reference_requires_exact_current_shape_and_redacts_bearer ... FAILED

failures:

---- reference_requires_exact_current_shape_and_redacts_bearer stdout ----

thread 'reference_requires_exact_current_shape_and_redacts_bearer' (1075147) panicked at crates/extension-sdk/tests/artifacts.rs:24:40:
called `Result::unwrap_err()` on an `Ok` value: ArtifactReference([redacted])
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    reference_requires_exact_current_shape_and_redacts_bearer

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 2 filtered out; finished in 0.00s

error: test failed, to rerun pass `-p sodashitsu-extension-sdk --test artifacts`
```


T1全SDK回帰: Rust 40 unique PASS、Node通常51 unique PASS。最初Node native-codecファイルはSODA_NODE_CODEC_BIN未指定で起動assertに失敗（raw t1-node-suite.log）、実peerをbuildしそのファイルの2 uniqueだけ再実行PASS。Node合計53 unique、繰返しの5scopedは加算しない。TypeScript strictとSDK all-targets clippy -D warnings／workspace fmtもPASS。SDK module追加に伴うpackaging fixture列挙を更新済み、実package smokeはT3／親で確認する。

## T2 作者例と表示lifecycle
両実processのstdio契約2 unique PASS（native Authority／HTTP証明とは呼ばない）。実current FrameHost＋served opaque script consumerのDOM timing 1 unique PASS。初回はbusy中disabledになったopenへの自動focus復帰を誤期待し失敗（t2-browser-lifecycle.log）。新しい利用者focusをcloseボタンへ明示移動して、遅い失敗応答がそれを維持する正しい観測へ直した。artifact bodyの実配信／actual SDK+Authority全結合はT3／親へ残す。3単一保護負対照は実例／実DOMでnamed failureを観測し、exact sources SHAとRust実行体を復元した。

### t2-negative-browser-epoch.log

```text

Running 1 test using 1 worker

(node:1099777) Warning: The 'NO_COLOR' env is ignored due to the 'FORCE_COLOR' env being set.
(Use `node --trace-warnings ...` to show where the warning was created)


[1/1] tests/display-frame.spec.ts:198:1 › artifact example discards late closed epochs and old frame replies without stealing focus
  1) tests/display-frame.spec.ts:198:1 › artifact example discards late closed epochs and old frame replies without stealing focus 

    Error: expect(locator).toHaveText(expected) failed

    Locator:  locator('iframe').contentFrame().getByRole('status')
    Expected: "閉じています"
    Received: "表示中"
    Timeout:  8000ms

    Call log:
      - Expect "toHaveText" locator('iframe').contentFrame().getByRole('status') with timeout 8000ms
      - waiting for locator('iframe').contentFrame().getByRole('status')
        20 × locator resolved to <p id="status" role="status">表示中</p>
           - unexpected value "表示中"


      212 |  expect(await deliver(valid)).toBe(true);
      213 |  // The synchronous bridge data is observed through DOM, not a fixed sleep.
    > 214 |  await expect(frame.getByRole('status')).toHaveText('閉じています');
          |                                          ^
      215 |  await expect(frame.locator('iframe')).toHaveCount(0);await expect(page.locator('#head')).toBeFocused();
      216 |  await open.press('Enter');await expect.poll(async()=> (await events(page)).length).toBe(4);
      217 |  const current=(await events(page))[3] as typeof action;
        at /workspaces/sodashiitsu-rust/web/tests/display-frame.spec.ts:214:42

    attachment #1: screenshot (image/png) ──────────────────────────────────────────────────────────
    test-results/display-frame-artifact-exa-9b466-lies-without-stealing-focus/test-failed-1.png
    ────────────────────────────────────────────────────────────────────────────────────────────────

    Error Context: test-results/display-frame-artifact-exa-9b466-lies-without-stealing-focus/error-context.md


  1 failed
    tests/display-frame.spec.ts:198:1 › artifact example discards late closed epochs and old frame replies without stealing focus 
```

### t2-negative-node-version.log

```text
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/scripts/check_artifact_examples.py", line 46, in <module>
    action('open',3,uid());action('open',4);opening(4,False)
                                            ^^^^^^^^^^^^^^^^
  File "/workspaces/sodashiitsu-rust/scripts/check_artifact_examples.py", line 38, in opening
    v=read();assert v['method']=='display.send';assert v['params']['data']==dict(nonce=nonce,epoch=str(epoch),status='opened',path='/display-artifacts/'+'a'*64) if success else v['params']['data']==dict(nonce=nonce,epoch=str(epoch),status='error')
                                                       ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
AssertionError
```

### t2-negative-rust-version.log

```text
   Compiling sodashitsu-extension-sdk v0.1.0 (/workspaces/sodashiitsu-rust/crates/extension-sdk)
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 0.61s
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/scripts/check_artifact_examples.py", line 46, in <module>
    action('open',3,uid());action('open',4);opening(4,False)
                                            ^^^^^^^^^^^^^^^^
  File "/workspaces/sodashiitsu-rust/scripts/check_artifact_examples.py", line 38, in opening
    v=read();assert v['method']=='display.send';assert v['params']['data']==dict(nonce=nonce,epoch=str(epoch),status='opened',path='/display-artifacts/'+'a'*64) if success else v['params']['data']==dict(nonce=nonce,epoch=str(epoch),status='error')
                                                       ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
AssertionError
```


T2追加負対照: nonce保護だけを外し、後続errorのDOM反映後にも不正iframeが残る実assert失敗を確認。T2負対照は計4件、再実行件数は加算しない。

```text

Running 1 test using 1 worker

(node:1123393) Warning: The 'NO_COLOR' env is ignored due to the 'FORCE_COLOR' env being set.
(Use `node --trace-warnings ...` to show where the warning was created)


[1/1] tests/display-frame.spec.ts:198:1 › artifact example discards late closed epochs and old frame replies without stealing focus
  1) tests/display-frame.spec.ts:198:1 › artifact example discards late closed epochs and old frame replies without stealing focus 

    Error: expect(locator).toHaveCount(expected) failed

    Locator:  locator('iframe').contentFrame().locator('iframe')
    Expected: 0
    Received: 1
    Timeout:  8000ms

    Call log:
      - Expect "toHaveCount" locator('iframe').contentFrame().locator('iframe') with timeout 8000ms
      - waiting for locator('iframe').contentFrame().locator('iframe')
        20 × locator resolved to 1 element
           - unexpected value "1"


      218 |  expect(await deliver({...valid,...current.data,nonce:'c'.repeat(32)})).toBe(true);
      219 |  expect(await deliver({...valid,...current.data,path:'/api/v1/state'})).toBe(true);
    > 220 |  await expect(frame.locator('iframe')).toHaveCount(0);
          |                                        ^
      221 |  await close.focus();
      222 |  expect(await deliver({...current.data,status:'error'})).toBe(true);
      223 |  await expect(frame.getByRole('status')).toHaveText('成果物を開けませんでした');
        at /workspaces/sodashiitsu-rust/web/tests/display-frame.spec.ts:220:40

    attachment #1: screenshot (image/png) ──────────────────────────────────────────────────────────
    test-results/display-frame-artifact-exa-9b466-lies-without-stealing-focus/test-failed-1.png
    ────────────────────────────────────────────────────────────────────────────────────────────────

    Error Context: test-results/display-frame-artifact-exa-9b466-lies-without-stealing-focus/error-context.md


  1 failed
    tests/display-frame.spec.ts:198:1 › artifact example discards late closed epochs and old frame replies without stealing focus 
```

## T3 実結合入口と現在docs
恒久 `./scripts/smoke --artifacts` は実SDK stdio2と実server/current session grant/Source/HTTP/served Vueのbrowser2を通過。browser2はRust/Nodeの同じcaseを拡張したもの、過去の繰返しを加算しない。Rustでは別の実runの既知bearerを取得し、fetch／子frame拒否・直接HEAD200・自身navigation許可を実browserで確認した。両言語で5MiB超、HEAD長さ/本文0、現在view→main、typed入力/実clipboard keyboard paste/wheel非漏洩、Tabで子から外側→Space close→Escape、本来のPTY入力再開、closeとscript off後404を確認。

初回はWebSocket constructorからの復帰を接続成功と誤判定したfixtureが失敗。実onopenとconnect-srcの実securitypolicyviolationをDOMへ記録するよう修正。peer追加試験の初回はconfig変更により破棄済みの旧consumer frameを再利用し失敗。実新frameで利用者が明示的に開き直して観測する試験へ修正した。製品の成功を偽造しない。型検査PASS、actual native/JS package fixtureのpack/install/update/enable/disable/remove回帰PASS。既存118 browser回帰とCSP追加負対照、committed外部smokeはこの時点でまだ実行中／後続test。

### coding中の試験修正前raw

#### t3-integration-r1.log

```text

Running 2 tests using 1 worker

(node:1130235) Warning: The 'NO_COLOR' env is ignored due to the 'FORCE_COLOR' env being set.
(Use `node --trace-warnings ...` to show where the warning was created)


[1/2] tests/artifacts-integration.spec.ts:25:44 › actual Rust artifact SDK displays large project HTML, isolates ordinary networking, closes and revokes
  1) tests/artifacts-integration.spec.ts:25:44 › actual Rust artifact SDK displays large project HTML, isolates ordinary networking, closes and revokes 

    Error: expect(locator).toHaveText(expected) failed

    Locator:  getByRole('region', { name: 'Rust artifact view', exact: true }).locator('iframe').contentFrame().locator('iframe[title="成果物"]').contentFrame().locator('#security')
    Expected: "api-denied,artifact-fetch-denied,eval-denied,frame-blocked,parent-denied,worker-blocked,ws-denied"
    Received: "api-denied,artifact-fetch-denied,eval-denied,frame-blocked,parent-denied,worker-blocked,ws-open"
    Timeout:  10000ms

    Call log:
      - Expect "toHaveText" getByRole('region', { name: 'Rust artifact view', exact: true }).locator('iframe').contentFrame().locator('iframe[title="成果物"]').contentFrame().locator('#security') with timeout 10000ms
      - waiting for getByRole('region', { name: 'Rust artifact view', exact: true }).locator('iframe').contentFrame().locator('iframe[title="成果物"]').contentFrame().locator('#security')
        24 × locator resolved to <p id="security">api-denied,artifact-fetch-denied,eval-denied,fram…</p>
           - unexpected value "api-denied,artifact-fetch-denied,eval-denied,frame-blocked,parent-denied,worker-blocked,ws-open"


      44 |  await open.press('Enter');const artifact=outer.frameLocator('iframe[title="成果物"]');
      45 |  await expect(artifact.getByRole('heading',{name:'成果物の実配信',exact:true})).toBeVisible();
    > 46 |  await expect(artifact.locator('#security')).toHaveText('api-denied,artifact-fetch-denied,eval-denied,frame-blocked,parent-denied,worker-blocked,ws-denied');
         |                                              ^
      47 |  const path=await outer.locator('iframe[title="成果物"]').getAttribute('src');if(!path||!/^\/display-artifacts\/[0-9a-f]{64}$/.test(path))throw Error('current artifact reference missing');
      48 |  const head=await page.request.head(soda.url+path);expect(head.status()).toBe(200);expect(Number(head.headers()['content-length'])).toBe(Buffer.byteLength(content));expect((await head.body()).length).toBe(0);expect(head.headers()['cache-control']).toBe('no-store');expect(head.headers()['content-security-policy']).not.toContain('allow-same-origin');
      49 |  await artifact.getByRole('textbox',{name:'成果物の入力',exact:true}).fill('inside');await artifact.getByRole('textbox').press('End');await page.keyboard.type(' text');await expect(artifact.getByRole('textbox')).toHaveValue('inside text');
        at /workspaces/sodashiitsu-rust/web/tests/artifacts-integration.spec.ts:46:46

    attachment #1: screenshot (image/png) ──────────────────────────────────────────────────────────
    test-results/artifacts-integration-actu-ff1af-tworking-closes-and-revokes/test-failed-1.png
    ────────────────────────────────────────────────────────────────────────────────────────────────

    Error Context: test-results/artifacts-integration-actu-ff1af-tworking-closes-and-revokes/error-context.md


(node:1130842) Warning: The 'NO_COLOR' env is ignored due to the 'FORCE_COLOR' env being set.
(Use `node --trace-warnings ...` to show where the warning was created)


[2/2] tests/artifacts-integration.spec.ts:25:44 › actual Node artifact SDK displays large project HTML, isolates ordinary networking, closes and revokes
  2) tests/artifacts-integration.spec.ts:25:44 › actual Node artifact SDK displays large project HTML, isolates ordinary networking, closes and revokes 

    Error: expect(locator).toHaveText(expected) failed

    Locator:  getByRole('region', { name: 'Node artifact view', exact: true }).locator('iframe').contentFrame().locator('iframe[title="成果物"]').contentFrame().locator('#security')
    Expected: "api-denied,artifact-fetch-denied,eval-denied,frame-blocked,parent-denied,worker-blocked,ws-denied"
    Received: "api-denied,artifact-fetch-denied,eval-denied,frame-blocked,parent-denied,worker-blocked,ws-open"
    Timeout:  10000ms

    Call log:
      - Expect "toHaveText" getByRole('region', { name: 'Node artifact view', exact: true }).locator('iframe').contentFrame().locator('iframe[title="成果物"]').contentFrame().locator('#security') with timeout 10000ms
      - waiting for getByRole('region', { name: 'Node artifact view', exact: true }).locator('iframe').contentFrame().locator('iframe[title="成果物"]').contentFrame().locator('#security')
        23 × locator resolved to <p id="security">api-denied,artifact-fetch-denied,eval-denied,fram…</p>
           - unexpected value "api-denied,artifact-fetch-denied,eval-denied,frame-blocked,parent-denied,worker-blocked,ws-open"


      44 |  await open.press('Enter');const artifact=outer.frameLocator('iframe[title="成果物"]');
      45 |  await expect(artifact.getByRole('heading',{name:'成果物の実配信',exact:true})).toBeVisible();
    > 46 |  await expect(artifact.locator('#security')).toHaveText('api-denied,artifact-fetch-denied,eval-denied,frame-blocked,parent-denied,worker-blocked,ws-denied');
         |                                              ^
      47 |  const path=await outer.locator('iframe[title="成果物"]').getAttribute('src');if(!path||!/^\/display-artifacts\/[0-9a-f]{64}$/.test(path))throw Error('current artifact reference missing');
      48 |  const head=await page.request.head(soda.url+path);expect(head.status()).toBe(200);expect(Number(head.headers()['content-length'])).toBe(Buffer.byteLength(content));expect((await head.body()).length).toBe(0);expect(head.headers()['cache-control']).toBe('no-store');expect(head.headers()['content-security-policy']).not.toContain('allow-same-origin');
      49 |  await artifact.getByRole('textbox',{name:'成果物の入力',exact:true}).fill('inside');await artifact.getByRole('textbox').press('End');await page.keyboard.type(' text');await expect(artifact.getByRole('textbox')).toHaveValue('inside text');
        at /workspaces/sodashiitsu-rust/web/tests/artifacts-integration.spec.ts:46:46

    attachment #1: screenshot (image/png) ──────────────────────────────────────────────────────────
    test-results/artifacts-integration-actu-a793b-tworking-closes-and-revokes/test-failed-1.png
    ────────────────────────────────────────────────────────────────────────────────────────────────

    Error Context: test-results/artifacts-integration-actu-a793b-tworking-closes-and-revokes/error-context.md


  2 failed
    tests/artifacts-integration.spec.ts:25:44 › actual Rust artifact SDK displays large project HTML, isolates ordinary networking, closes and revokes 
    tests/artifacts-integration.spec.ts:25:44 › actual Node artifact SDK displays large project HTML, isolates ordinary networking, closes and revokes 
```

#### t3-integration-peer.log

```text

Running 1 test using 1 worker

(node:1142417) Warning: The 'NO_COLOR' env is ignored due to the 'FORCE_COLOR' env being set.
(Use `node --trace-warnings ...` to show where the warning was created)


[1/1] tests/artifacts-integration.spec.ts:25:44 › actual Rust artifact SDK displays large project HTML, isolates ordinary networking, closes and revokes
  1) tests/artifacts-integration.spec.ts:25:44 › actual Rust artifact SDK displays large project HTML, isolates ordinary networking, closes and revokes 

    TimeoutError: locator.elementHandle: Timeout 15000ms exceeded.
    Call log:
      - waiting for getByRole('region', { name: 'Rust artifact view', exact: true }).locator('iframe').contentFrame().locator('iframe[title="成果物"]')


      51 |   const peer=page.getByRole('region',{name:'Rust artifact peer',exact:true});await peer.getByRole('button',{name:'操作を始める',exact:true}).click();await peer.frameLocator('iframe').getByRole('button',{name:'成果物を開く',exact:true}).click();await expect(peer.frameLocator('iframe').frameLocator('iframe[title="成果物"]').getByRole('heading',{name:'成果物の実配信',exact:true})).toBeVisible();
      52 |   const peerPath=await peer.frameLocator('iframe').locator('iframe[title="成果物"]').getAttribute('src');if(!peerPath)throw Error('peer reference missing');
    > 53 |   const child=await (await outer.locator('iframe[title="成果物"]').elementHandle())!.contentFrame();if(!child)throw Error('artifact frame missing');
         |                                                                 ^
      54 |   expect(await child.evaluate(async path=>{try{await fetch(path);return false;}catch{return true;}},peerPath)).toBe(true);
      55 |   expect(await child.evaluate(path=>new Promise<boolean>(resolve=>{
      56 |    const listener=(event:SecurityPolicyViolationEvent)=>{if(event.effectiveDirective==='frame-src'){removeEventListener('securitypolicyviolation',listener);resolve(true);}};
        at /workspaces/sodashiitsu-rust/web/tests/artifacts-integration.spec.ts:53:65

    attachment #1: screenshot (image/png) ──────────────────────────────────────────────────────────
    test-results/artifacts-integration-actu-ff1af-tworking-closes-and-revokes/test-failed-1.png
    ────────────────────────────────────────────────────────────────────────────────────────────────

    Error Context: test-results/artifacts-integration-actu-ff1af-tworking-closes-and-revokes/error-context.md


  1 failed
    tests/artifacts-integration.spec.ts:25:44 › actual Rust artifact SDK displays large project HTML, isolates ordinary networking, closes and revokes 
```

## formal test R1: 既存Web回帰2件失敗
$ ./scripts/smoke --web

```text

Running 118 tests using 1 worker

(node:1139313) Warning: The 'NO_COLOR' env is ignored due to the 'FORCE_COLOR' env being set.
(Use `node --trace-warnings ...` to show where the warning was created)


[1/118] tests/apps-ui.spec.ts:18:1 › selected main and UUID view mount once; unselected mobile never reads or becomes ready
[2/118] tests/apps-ui.spec.ts:24:1 › disclosure releases the frame and explicit opening reads it again; inactive closes all resources
[3/118] tests/apps-ui.spec.ts:29:1 › all fixed placements keep headings and the center reachable at desktop and narrow widths
[4/118] tests/apps-ui.spec.ts:36:1 › script engagement uses the shared trusted focus owner and Escape restores its live heading
[5/118] tests/apps-ui.spec.ts:43:1 › named native dialog cancels without a mutation and returns focus to its live opener
[6/118] tests/apps-ui.spec.ts:46:1 › main, view target placement and project changes require explicit single confirmation
[7/118] tests/apps-ui.spec.ts:52:1 › actual connection generation rejects a confirmation and focuses the live heading
[8/118] tests/apps-ui.spec.ts:55:1 › public operation schemas stay text and exact integer JSON survives explicit confirmation
[9/118] tests/apps-ui.spec.ts:58:1 › late public list after closing does not steal focus or survive reopening, and modal keys stay inside
[10/118] tests/apps-ui.spec.ts:62:1 › current source change discards an unsubmitted confirmation and invalid JSON never reaches the owner
[11/118] tests/apps-ui.spec.ts:66:1 › narrow named dialog keeps confirmation and cancellation controls reachable
[12/118] tests/apps-ui.spec.ts:69:1 › pending public list is cancelled on a current epoch change and gives a new selection instruction
[13/118] tests/apps-ui.spec.ts:75:1 › served App opens a real Node app without a PTY and routes closure through the guarded config owner
[14/118] tests/apps-ui.spec.ts:94:1 › composed narrow app selects the mobile face before any body read and never mounts duplicate generic surfaces
[15/118] tests/apps-ui.spec.ts:97:1 › asynchronous config rejection exposes the fixed current target reason with its actual effect
[16/118] tests/browser.spec.ts:9:1 › login, cancel, shell, native Unicode/IME/clipboard, focus and narrow geometry
[17/118] tests/browser.spec.ts:35:1 › stop/cancel/new run/delete and normal restart keep UUIDs without adopting a process
[18/118] tests/browser.spec.ts:47:1 › network reconnect gets a new connection and never replays an old input batch
[19/118] tests/browser.spec.ts:56:1 › malformed current frames stop input until explicit reconnect; logout revokes the other tab
[20/118] tests/browser.spec.ts:65:1 › failed start and oversized paste are visible failures without an implicit fallback
[21/118] tests/browser.spec.ts:72:1 › actual VT history, attributes, alternate screen and enhanced input reach the same raw process
[22/118] tests/browser.spec.ts:111:1 › repeated subscription failures stop automatic reconnect after six attempts
[23/118] tests/browser.spec.ts:118:1 › keyboard alone reaches dialogs, pane selection, history and copy after process exit
[24/118] tests/browser.spec.ts:128:1 › a pending first commit keeps select-all disabled and never focuses an unpainted terminal
[25/118] tests/browser.spec.ts:137:1 › malformed native wide-cell layout closes without rendering or ACK
[26/118] tests/browser.spec.ts:146:1 › workspace tabs add, split, name, reorder and close real panes
[27/118] tests/browser.spec.ts:168:1 › a delayed created pane deleted by another client never leaves the browser on a missing selection
[28/118] tests/browser.spec.ts:181:1 › a delayed add result preserves a manually focused inactive tab after closing the pending dialog
[29/118] tests/browser.spec.ts:192:1 › keyboard alone manages tabs and panes in a narrow viewport without leaking UI keys
[30/118] tests/browser.spec.ts:206:1 › stale dialog targets and malformed topology replies stay visible without retargeting a pane
[31/118] tests/browser.spec.ts:219:1 › a failed late reply keeps a different tab focus and never resends an accepted add
[32/118] tests/browser.spec.ts:228:1 › closing a tab rechecks a changed confirmation set before sending any close
[33/118] tests/browser.spec.ts:239:1 › the server rejects an unseen changed close set before any pane exits and the UI asks again
[34/118] tests/browser.spec.ts:253:1 › a delayed native close event cannot clear a newly reopened confirmation
[35/118] tests/browser.spec.ts:261:1 › nested panes retain their own output, splitter preview cancels, and zoom restores running panes
[36/118] tests/browser.spec.ts:303:1 › real 9, 32 and 64 panes render individually and a slow tail retires before 63 paced unsubscriptions
  1) tests/browser.spec.ts:303:1 › real 9, 32 and 64 panes render individually and a slow tail retires before 63 paced unsubscriptions 

    Error: expect(received).toBe(expected) // Object.is equality

    Expected: 202
    Received: 401

      338 |  const oldRun=(await status(page,soda,panes[0]!.id)).run_id,welcomes=wire.received.filter(frame=>frame.event==='welcome').length;
      339 |  holdPane=tail.id;
    > 340 |  const response=await page.request.post(soda.url+`/api/v1/panes/${tail.id}/input`,{data:Buffer.from('X'),headers:{'Content-Type':'application/octet-stream','Soda-Connection-Id':connection,'Soda-Run-Id':tailStatus.run_id!}});expect(response.status()).toBe(202);
          |                                                                                                                                                                                                                                                           ^
      341 |  await expect.poll(()=>holding).toBe(true);await expect.poll(()=>wire.received.some(frame=>frame.event==='terminal_begin'&&frame.pane_id===tail.id&&frame.sequence===heldSequence)).toBe(true);
      342 |  const before=wire.sent.filter(frame=>frame.method==='pane_unsubscribe').length;
      343 |  await otherTab.click();await expect.poll(()=>wire.sent.filter(frame=>frame.method==='pane_unsubscribe').length).toBeGreaterThan(before);
        at /workspaces/sodashiitsu-rust/web/tests/browser.spec.ts:340:251

    attachment #1: screenshot (image/png) ──────────────────────────────────────────────────────────
    test-results/browser-real-9-32-and-64-p-2e822-re-63-paced-unsubscriptions/test-failed-1.png
    ────────────────────────────────────────────────────────────────────────────────────────────────

    Error Context: test-results/browser-real-9-32-and-64-p-2e822-re-63-paced-unsubscriptions/error-context.md


(node:1146701) Warning: The 'NO_COLOR' env is ignored due to the 'FORCE_COLOR' env being set.
(Use `node --trace-warnings ...` to show where the warning was created)


[37/118] tests/browser.spec.ts:352:1 › a delayed pane status and first paint preserve a newer keyboard focus on an inactive tab
[38/118] tests/browser.spec.ts:365:1 › a hidden status HTTP read aborts before it can block another panes in-flight unsubscribe
[39/118] tests/browser.spec.ts:387:1 › pane mouse and paste ownership survives remote focus, remote zoom and narrow keyboard selection
[40/118] tests/browser.spec.ts:411:1 › a delayed zoom reply keeps a later keyboard focus on an inactive tab
[41/118] tests/browser.spec.ts:423:1 › closing the selected pane retains the surviving terminal widget and its input ownership
[42/118] tests/browser.spec.ts:435:1 › an accepted resize reports its original pane and run after switching tabs
[43/118] tests/browser.spec.ts:450:1 › restored app content has no terminal renderer or terminal subscriptions
[44/118] tests/display-browser.spec.ts:25:44 › actual Rust SDK drives current static/script Vue, exact integers, reconnect, policy and closure
[45/118] tests/display-browser.spec.ts:25:44 › actual Node SDK drives current static/script Vue, exact integers, reconnect, policy and closure
[46/118] tests/display-browser.spec.ts:48:1 › global script policy never substitutes for the actual extension allow
[47/118] tests/display-frame.spec.ts:53:1 › fixed public pages have distinct CSP/sandbox/permissions and no external script bridge entry
[48/118] tests/display-frame.spec.ts:72:1 › actual static opaque frame binds blank once, renders sanitized Markdown, and submits trusted string fields
[49/118] tests/display-frame.spec.ts:87:1 › parent rejects real opaque wrong-window/wrong-nonce/wrong-protocol bootstrap before accepting one current port
[50/118] tests/display-frame.spec.ts:111:1 › actual script frame preserves 64bit data, blocks parent/auth networking/eval, and ignores public-window action forgeries
[51/118] tests/display-frame.spec.ts:127:1 › static form is reachable from the parent head with Tab and submits with Enter
[52/118] tests/display-frame.spec.ts:140:1 › actual trusted Escape is captured before author code and returns focus to the live parent head
[53/118] tests/display-frame.spec.ts:148:1 › second iframe load closes the current realm and rejects old renderer/data observations
[54/118] tests/display-frame.spec.ts:157:1 › queued old port actions are discarded on close and cannot affect a replacement frame
[55/118] tests/display-frame.spec.ts:166:1 › static excessive DOM reports only fixed render_failed and removes the frame
[56/118] tests/display-frame.spec.ts:172:1 › visible frame ping has one pending ID, exact pong progress, and cleanup on close
[57/118] tests/display-frame.spec.ts:182:1 › visible unanswered ping closes after the real deadline while hidden host keeps no pending ping
[58/118] tests/display-frame.spec.ts:198:1 › artifact example discards late closed epochs and old frame replies without stealing focus
[59/118] tests/display-ui.spec.ts:23:1 › static panel and band preserve the terminal widget and focus through metadata and body changes
[60/118] tests/display-ui.spec.ts:37:1 › native disclosure closes the frame and reopening reads the current body without optimistic dismiss
[61/118] tests/display-ui.spec.ts:51:1 › static form Tab and Enter produce one current action and blocked frames accept no interaction
[62/118] tests/display-ui.spec.ts:61:1 › local body errors offer a read-only retry and narrow panes keep terminal and heads reachable
[63/118] tests/display-ui.spec.ts:72:1 › minimum-height pane keeps the terminal inside its actual available content height
[64/118] tests/display-ui.spec.ts:78:1 › narrow terminal without display panels uses the full available pane height
[65/118] tests/display-ui.spec.ts:84:1 › script interaction starts only after a trusted parent gesture and Escape restores the live head
[66/118] tests/display-ui.spec.ts:94:1 › actual unauthorized DOM focus is restored and three attempts close the pane script until cooldown
[67/118] tests/display-ui.spec.ts:109:1 › leaving or blocking script engagement and controlled visibility invalidation never restore stale focus
[68/118] tests/display-ui.spec.ts:124:1 › offscreen script frames cannot engage and scrolling away ends the current engagement
[69/118] tests/display-ui.spec.ts:131:1 › a child window focus attempt returns to the live static frame that previously held keyboard focus
[70/118] tests/display-ui.spec.ts:147:1 › display settings require confirmation, support keyboard cancellation, and return to the live opener
[71/118] tests/display-ui.spec.ts:154:1 › accepted settings keep the same operation ID when closed before the response and are never resent on reopening
[72/118] tests/display-ui.spec.ts:160:1 › a lost settings response is observed by its known ID without resending the mutation
[73/118] tests/display-ui.spec.ts:165:1 › actual saved preference and incomplete cleanup remain visible together for an uncertain settings result
[74/118] tests/display-ui.spec.ts:170:1 › late settings reads cannot overwrite a newer dialog lifetime
[75/118] tests/display-ui.spec.ts:175:1 › a connection change invalidates unsubmitted settings confirmation and requires a fresh current read
[76/118] tests/display-ui.spec.ts:181:1 › settings trap real keyboard focus and stop controlled paste and wheel events at the dialog boundary
[77/118] tests/display-ui.spec.ts:188:1 › completed display actions remain observable after their face disappears without claiming handler completion
[78/118] tests/display-ui.spec.ts:193:1 › settings automatic observation stops at thirty total reads across closing and reopening then permits only manual reads
[79/118] tests/display-ui.spec.ts:200:1 › disabling script settings confirms closure and submits the explicitly chosen false value
[80/118] tests/display-ui.spec.ts:204:1 › a changed actual generation rejects an old settings confirmation before accepting an intent
[81/118] tests/display-ui.spec.ts:208:45 › settings rejected effects do not label recorded preferences as saved
[82/118] tests/display-ui.spec.ts:208:45 › settings unknown effects do not label recorded preferences as saved
[83/118] tests/display-ui.spec.ts:215:1 › served header actions remain reachable at intermediate widths after adding display settings
[84/118] tests/display-ui.spec.ts:226:1 › an actual generation change before confirmation returns focus to the live dialog heading
[85/118] tests/display-ui.spec.ts:230:1 › policy result waiter observes the new operation among identical older saved preferences
[86/118] tests/display-ui.spec.ts:237:1 › author updates retain local disclosure and fetch the latest body only when explicitly opened
[87/118] tests/display-ui.spec.ts:244:1 › app content unmounts the terminal even while old terminal status is still present
[88/118] tests/extensions-browser.spec.ts:15:1 › actual Rust and Node peers expose full current registration, logs and explicit saved controls
[89/118] tests/extensions-browser.spec.ts:31:1 › project decisions confirm the actual root and complete JSON, and enabling does not approve it
[90/118] tests/extensions-browser.spec.ts:43:1 › modal traps keyboard, stops observations on close and stays within a 390px viewport
[91/118] tests/extensions-browser.spec.ts:59:1 › an accepted change survives close and reopen without replay or a late focus steal
[92/118] tests/extensions-browser.spec.ts:69:1 › closing an unsubmitted confirmation discards it while retaining no change request
[93/118] tests/extensions-browser.spec.ts:77:1 › returning from details restores the same registration button
[94/118] tests/extensions-browser.spec.ts:82:1 › periodic observation does not repeatedly fetch full registration JSON
[95/118] tests/extensions-browser.spec.ts:89:1 › a changed digest invalidates confirmation and removal falls back to the manager heading
[96/118] tests/extensions-browser.spec.ts:100:1 › a renewed real connection reads a known accepted result after a lost HTTP reply without replay
[97/118] tests/extensions-browser.spec.ts:115:1 › closing a pending registration read aborts it and ignores the late reply after reopen
[98/118] tests/extensions-browser.spec.ts:124:1 › session revocation clears private candidates and operation results from the UI
[99/118] tests/extensions-browser.spec.ts:133:1 › dismissing a completed result retains a keyboard focus inside the modal
[100/118] tests/extensions-browser.spec.ts:139:1 › keyboard alone selects, reads logs, cancels, confirms and returns without leaking PTY input
[101/118] tests/registrations-browser.spec.ts:18:1 › current managed metadata survives actual screen read confirmation and save
[102/118] tests/registrations-browser.spec.ts:31:1 › actual Rust and Node registrations save through the UI, preserve complete fields and order, remove and restart
[103/118] tests/registrations-browser.spec.ts:49:1 › project registration shows the resolved destination and still needs separate approval
[104/118] tests/registrations-browser.spec.ts:61:1 › manual source changes conflict without overwrite or replay and retain the submitted input for copying
[105/118] tests/registrations-browser.spec.ts:70:1 › duplicate keys reach native validation unchanged and a malformed source is never repaired by the UI
[106/118] tests/registrations-browser.spec.ts:78:1 › an accepted edit survives close, reopen and lost reply with only known-ID reads and no late focus steal
[107/118] tests/registrations-browser.spec.ts:85:1 › keyboard cancellation, narrow layout and text input stay inside the editor without PTY keys
[108/118] tests/registrations-browser.spec.ts:95:1 › connection renewal keeps a copyable draft but invalidates its old source and never rebinds a new version
[109/118] tests/registrations-browser.spec.ts:106:1 › a closed pending source read is aborted and cannot overwrite a later draft or steal focus
[110/118] tests/registrations-browser.spec.ts:114:1 › automatic result reads stop cumulatively at thirty across reopening and manual reads never restart them
[111/118] tests/registrations-browser.spec.ts:127:1 › session revocation removes private draft and retained registration outcomes before a new login
[112/118] tests/registrations-browser.spec.ts:134:1 › acknowledging a result or discarding a draft leaves keyboard focus inside the editor
[113/118] tests/registrations-browser.spec.ts:140:1 › a manual result read keeps focus inside while its button is disabled and the reply is delayed
[114/118] tests/registrations-browser.spec.ts:147:1 › connection loss during confirmation returns to a disabled copyable draft with focus still inside
[115/118] tests/registrations-browser.spec.ts:155:1 › changing the destination discards an unsubmitted confirmation and read never creates the missing project folder
[116/118] tests/registrations-browser.spec.ts:162:1 › saving identical current content reports no change and preserves original file bytes and permissions
[117/118] tests/registrations-browser.spec.ts:167:1 › a full 64KiB current document crosses the read envelope intact and every entry remains editable
  2) tests/registrations-browser.spec.ts:167:1 › a full 64KiB current document crosses the read envelope intact and every entry remains editable 

    Error: response.body: Protocol error (Network.getResponseBody): No data found for resource with given identifier
    Response body is not available for a response that was navigated away from. Read response.body() before triggering any navigation.

      168 |  const entries=['first','second'].map(id=>({id,execution:{kind:'native',program:'/tmp/not-executed',args:Array(4).fill('x'.repeat(8192))},description:null,enabled:false,allow:[],main_view:null,views:[],on_unresponsive:'pass',cwd:null}));
      169 |  const doc={schema_version:1,extensions:entries},excess=Buffer.byteLength(JSON.stringify(doc))-65536;expect(excess).toBeGreaterThan(0);expect(excess).toBeLessThan(8192);entries[1]!.execution.args[3]='x'.repeat(8192-excess);expect(Buffer.byteLength(JSON.stringify(doc))).toBe(65536);
    > 170 |  await configure(soda,entries);await login(page,soda);let responseBytes=0;page.on('response',r=>{if(r.url().endsWith('/extension-registrations/read'))void r.body().then(b=>{responseBytes=b.length;});});await open(page);await editor(page).getByRole('button',{name:'編集 second',exact:true}).click();const value=JSON.parse(await editor(page).getByLabel('登録内容（JSON・全項目）').inputValue());expect(value.execution.args[3]).toHaveLength(8192-excess);expect(value.enabled).toBe(false);await expect.poll(()=>responseBytes).toBeGreaterThan(65536);expect((await saved(soda)).extensions).toHaveLength(2);
          |                                                                                                                                                              ^
      171 | });
      172 |
      173 | test('one full document-sized entry remains editable when pretty printing would exceed the raw input limit',async({page,soda})=>{
        at _Page.<anonymous> (/workspaces/sodashiitsu-rust/web/tests/registrations-browser.spec.ts:170:158)

    Error: locator.click: Test ended.
    Call log:
      - waiting for getByRole('dialog', { name: '拡張の登録', exact: true }).getByRole('button', { name: '編集 second', exact: true })
        - locator resolved to <button type="button" class="quiet" data-registration-action="edit:second">編集 second</button>
      - attempting click action
        - waiting for element to be visible, enabled and stable
        - element is visible, enabled and stable
        - scrolling into view if needed
        - done scrolling
      - element was detached from the DOM, retrying


      168 |  const entries=['first','second'].map(id=>({id,execution:{kind:'native',program:'/tmp/not-executed',args:Array(4).fill('x'.repeat(8192))},description:null,enabled:false,allow:[],main_view:null,views:[],on_unresponsive:'pass',cwd:null}));
      169 |  const doc={schema_version:1,extensions:entries},excess=Buffer.byteLength(JSON.stringify(doc))-65536;expect(excess).toBeGreaterThan(0);expect(excess).toBeLessThan(8192);entries[1]!.execution.args[3]='x'.repeat(8192-excess);expect(Buffer.byteLength(JSON.stringify(doc))).toBe(65536);
    > 170 |  await configure(soda,entries);await login(page,soda);let responseBytes=0;page.on('response',r=>{if(r.url().endsWith('/extension-registrations/read'))void r.body().then(b=>{responseBytes=b.length;});});await open(page);await editor(page).getByRole('button',{name:'編集 second',exact:true}).click();const value=JSON.parse(await editor(page).getByLabel('登録内容（JSON・全項目）').inputValue());expect(value.execution.args[3]).toHaveLength(8192-excess);expect(value.enabled).toBe(false);await expect.poll(()=>responseBytes).toBeGreaterThan(65536);expect((await saved(soda)).extensions).toHaveLength(2);
          |                                                                                                                                                                                                                                                                                                 ^
      171 | });
      172 |
      173 | test('one full document-sized entry remains editable when pretty printing would exceed the raw input limit',async({page,soda})=>{
        at /workspaces/sodashiitsu-rust/web/tests/registrations-browser.spec.ts:170:289

    attachment #1: screenshot (image/png) ──────────────────────────────────────────────────────────
    test-results/registrations-browser-a-fu-0bff5-very-entry-remains-editable/test-failed-1.png
    ────────────────────────────────────────────────────────────────────────────────────────────────

    Error Context: test-results/registrations-browser-a-fu-0bff5-very-entry-remains-editable/error-context.md


(node:1163556) Warning: The 'NO_COLOR' env is ignored due to the 'FORCE_COLOR' env being set.
(Use `node --trace-warnings ...` to show where the warning was created)


[118/118] tests/registrations-browser.spec.ts:173:1 › one full document-sized entry remains editable when pretty printing would exceed the raw input limit
  2 failed
    tests/browser.spec.ts:303:1 › real 9, 32 and 64 panes render individually and a slow tail retires before 63 paced unsubscriptions 
    tests/registrations-browser.spec.ts:167:1 › a full 64KiB current document crosses the read envelope intact and every entry remains editable 
  116 passed (6.5m)
```

## T4 回帰fixture補正と負対照
無変更scoped2/2 PASS（root側の既存失敗の切分けはfull＋限定の2回で終了）。変更前base `0a0a8fe2f6788372de3c7a9e935178dd250f753f` の独立targetでは64-paneの同じHTTP401を再現、64KiB登録はPASS（baseline1回）。初回welcomeをcurrentとする試験側の誤りであり認可は緩めない。明示再接続＋最新実welcomeでPOSTするT4補正後、該当2件ともPASS。floating body readerは実最初の応答を所有して本文完了後に編集へ進む順へ補正。製品側の登録／認可のfallbackや自動再送は追加していない。

旧welcome選択だけへ戻した負対照は、強めた実再接続fixtureで確実にnamed HTTP401失敗。exact TSを復元した。response.bodyの補正は既存観測のawait順の修理であり、追加の製品回帰testとして件数や負対照を水増ししない。

artifactのconnect-srcだけを緩めた実release再build／実browser負対照もnamed security DOM assertionが失敗した。source bytesとSHAを復元しreleaseも再buildした。変異中は別edit/build/reviewを並行せず、変異後の再検証は別positiveへ記録する。

### t3-regression-baseline.log

```text

Running 2 tests using 1 worker

(node:1172527) Warning: The 'NO_COLOR' env is ignored due to the 'FORCE_COLOR' env being set.
(Use `node --trace-warnings ...` to show where the warning was created)


[1/2] tests/browser.spec.ts:303:1 › real 9, 32 and 64 panes render individually and a slow tail retires before 63 paced unsubscriptions
  1) tests/browser.spec.ts:303:1 › real 9, 32 and 64 panes render individually and a slow tail retires before 63 paced unsubscriptions 

    Error: expect(received).toBe(expected) // Object.is equality

    Expected: 202
    Received: 401

      338 |  const oldRun=(await status(page,soda,panes[0]!.id)).run_id,welcomes=wire.received.filter(frame=>frame.event==='welcome').length;
      339 |  holdPane=tail.id;
    > 340 |  const response=await page.request.post(soda.url+`/api/v1/panes/${tail.id}/input`,{data:Buffer.from('X'),headers:{'Content-Type':'application/octet-stream','Soda-Connection-Id':connection,'Soda-Run-Id':tailStatus.run_id!}});expect(response.status()).toBe(202);
          |                                                                                                                                                                                                                                                           ^
      341 |  await expect.poll(()=>holding).toBe(true);await expect.poll(()=>wire.received.some(frame=>frame.event==='terminal_begin'&&frame.pane_id===tail.id&&frame.sequence===heldSequence)).toBe(true);
      342 |  const before=wire.sent.filter(frame=>frame.method==='pane_unsubscribe').length;
      343 |  await otherTab.click();await expect.poll(()=>wire.sent.filter(frame=>frame.method==='pane_unsubscribe').length).toBeGreaterThan(before);
        at /tmp/soda-native-live-external-omw5fkrr/worktree/web/tests/browser.spec.ts:340:251

    attachment #1: screenshot (image/png) ──────────────────────────────────────────────────────────
    test-results/browser-real-9-32-and-64-p-2e822-re-63-paced-unsubscriptions/test-failed-1.png
    ────────────────────────────────────────────────────────────────────────────────────────────────

    Error Context: test-results/browser-real-9-32-and-64-p-2e822-re-63-paced-unsubscriptions/error-context.md


(node:1173130) Warning: The 'NO_COLOR' env is ignored due to the 'FORCE_COLOR' env being set.
(Use `node --trace-warnings ...` to show where the warning was created)


[2/2] tests/registrations-browser.spec.ts:167:1 › a full 64KiB current document crosses the read envelope intact and every entry remains editable
  1 failed
    tests/browser.spec.ts:303:1 › real 9, 32 and 64 panes render individually and a slow tail retires before 63 paced unsubscriptions 
  1 passed (18.9s)
```

### t4-negative-current-connection.log

```text

Running 1 test using 1 worker

(node:1181887) Warning: The 'NO_COLOR' env is ignored due to the 'FORCE_COLOR' env being set.
(Use `node --trace-warnings ...` to show where the warning was created)


[1/1] tests/browser.spec.ts:303:1 › real 9, 32 and 64 panes render individually and a slow tail retires before 63 paced unsubscriptions
  1) tests/browser.spec.ts:303:1 › real 9, 32 and 64 panes render individually and a slow tail retires before 63 paced unsubscriptions 

    Error: expect(received).toBe(expected) // Object.is equality

    Expected: 202
    Received: 401

      345 |  const oldRun=(await status(page,soda,panes[0]!.id)).run_id,welcomes=wire.received.filter(frame=>frame.event==='welcome').length;
      346 |  holdPane=tail.id;
    > 347 |  const response=await page.request.post(soda.url+`/api/v1/panes/${tail.id}/input`,{data:Buffer.from('X'),headers:{'Content-Type':'application/octet-stream','Soda-Connection-Id':connection,'Soda-Run-Id':tailStatus.run_id!}});expect(response.status()).toBe(202);
          |                                                                                                                                                                                                                                                           ^
      348 |  await expect.poll(()=>holding).toBe(true);await expect.poll(()=>wire.received.some(frame=>frame.event==='terminal_begin'&&frame.pane_id===tail.id&&frame.sequence===heldSequence)).toBe(true);
      349 |  const before=wire.sent.filter(frame=>frame.method==='pane_unsubscribe').length;
      350 |  await otherTab.click();await expect.poll(()=>wire.sent.filter(frame=>frame.method==='pane_unsubscribe').length).toBeGreaterThan(before);
        at /workspaces/sodashiitsu-rust/web/tests/browser.spec.ts:347:251

    attachment #1: screenshot (image/png) ──────────────────────────────────────────────────────────
    test-results/browser-real-9-32-and-64-p-2e822-re-63-paced-unsubscriptions/test-failed-1.png
    ────────────────────────────────────────────────────────────────────────────────────────────────

    Error Context: test-results/browser-real-9-32-and-64-p-2e822-re-63-paced-unsubscriptions/error-context.md


  1 failed
    tests/browser.spec.ts:303:1 › real 9, 32 and 64 panes render individually and a slow tail retires before 63 paced unsubscriptions 
```

### t3-negative-browser-connect.log

```text
   Compiling sodashitsu-server v0.1.0 (/workspaces/sodashiitsu-rust/crates/server)
    Finished `release` profile [optimized] target(s) in 19.95s

Running 1 test using 1 worker

(node:1184332) Warning: The 'NO_COLOR' env is ignored due to the 'FORCE_COLOR' env being set.
(Use `node --trace-warnings ...` to show where the warning was created)


[1/1] tests/artifacts-integration.spec.ts:25:44 › actual Rust artifact SDK displays large project HTML, isolates ordinary networking, closes and revokes
  1) tests/artifacts-integration.spec.ts:25:44 › actual Rust artifact SDK displays large project HTML, isolates ordinary networking, closes and revokes 

    Error: expect(locator).toHaveText(expected) failed

    Locator:  getByRole('region', { name: 'Rust artifact view', exact: true }).locator('iframe').contentFrame().locator('iframe[title="成果物"]').contentFrame().locator('#security')
    Expected: "api-denied,artifact-fetch-denied,eval-denied,frame-blocked,parent-denied,worker-blocked,ws-denied"
    Received: "api-denied,artifact-fetch-denied,eval-denied,frame-blocked,parent-denied,worker-blocked"
    Timeout:  10000ms

    Call log:
      - Expect "toHaveText" getByRole('region', { name: 'Rust artifact view', exact: true }).locator('iframe').contentFrame().locator('iframe[title="成果物"]').contentFrame().locator('#security') with timeout 10000ms
      - waiting for getByRole('region', { name: 'Rust artifact view', exact: true }).locator('iframe').contentFrame().locator('iframe[title="成果物"]').contentFrame().locator('#security')
        24 × locator resolved to <p id="security">api-denied,artifact-fetch-denied,eval-denied,fram…</p>
           - unexpected value "api-denied,artifact-fetch-denied,eval-denied,frame-blocked,parent-denied,worker-blocked"


      45 |  await open.press('Enter');const artifact=outer.frameLocator('iframe[title="成果物"]');
      46 |  await expect(artifact.getByRole('heading',{name:'成果物の実配信',exact:true})).toBeVisible();
    > 47 |  await expect(artifact.locator('#security')).toHaveText('api-denied,artifact-fetch-denied,eval-denied,frame-blocked,parent-denied,worker-blocked,ws-denied');
         |                                              ^
      48 |  let path=await outer.locator('iframe[title="成果物"]').getAttribute('src');if(!path||!/^\/display-artifacts\/[0-9a-f]{64}$/.test(path))throw Error('current artifact reference missing');
      49 |  if(kind==='Rust'){
      50 |   await openManager(page);await manager(page).getByRole('button',{name:'ビューを追加: Rust artifact peer',exact:true}).click();await submit(page);await closeManager(page);
        at /workspaces/sodashiitsu-rust/web/tests/artifacts-integration.spec.ts:47:46

    attachment #1: screenshot (image/png) ──────────────────────────────────────────────────────────
    test-results/artifacts-integration-actu-ff1af-tworking-closes-and-revokes/test-failed-1.png
    ────────────────────────────────────────────────────────────────────────────────────────────────

    Error Context: test-results/artifacts-integration-actu-ff1af-tworking-closes-and-revokes/error-context.md


  1 failed
    tests/artifacts-integration.spec.ts:25:44 › actual Rust artifact SDK displays large project HTML, isolates ordinary networking, closes and revokes 
```


## formal test R2 の被覆（slice）
主要母集団はRust SDK40、Node SDK53、既存browser118、実artifact SDK browser2、作者例stdio2の215 unique。consumer timingの1はbrowser118内、各再実行やNode別versionは加算しない。既存Webの初回116pass＋T4修正後の該当2passを合わせて118、理由なく全体を再実行しない。package111の既存unitとpack/install等の回帰は別の補助証拠で、主要母集団へ足さない。

| 基準 | この子の確認／親への引継ぎ |
| --- | --- |
| AC1 | 両SDKのstrict値と実runのcurrent view/main/projectで開閉。偽run／無許可／scope／未binding拒否のactual runtime試験は02の証跡を親が合わせて受入 |
| AC2 | FS安全性は01/02のslice。SDKは正確metadataを作るだけで権限を与えず、受入は親で統合 |
| AC3 | 実closeとscript off後404。その他expiry/project ABA/stop/accepted IOは02の証跡を親が合わせる |
| AC4 | 実5MiB超HTML・HEAD長さ/本文0・opaque表示。全byte一致／slow/cancelやmethod等は02と合わせる |
| AC5 | strict値/secret診断/no retry/実表示失敗。有限quota／FD／IO所有は01/02と合わせる |
| AC6 | actual served DOM/通常APIとartifact fetch/WS/子frame/worker/eval拒否、別実run bearerのfetch/子frame拒否・直接HEADと自身navigation可、実keyboard paste/key/wheelのPTY非漏洩 |
| AC7 | SDK/current Authority/HTTP/Vue接続と10 valid単一保護負対照、各task local commit/cross R2ゼロ。committed独立target smokeとfresh finalは完了後追記 |
| AC-I1 | named open/close、失敗の固定status、close後404 |
| AC-I2 | current display id/version／frame nonce＋epoch、unknown SDK no retryとlate破棄の実DOM。IO取消所有は02を親が合わせる |
| AC-I3 | Enter/Space/実Tab退出/Escape、opaque子内Escapeの限界を記載 |
| AC-I4 | consumer実DOMでlate失敗/閉じた世代が新focusを奪わず、破棄後dataを拒否。iframeへfocus呼出し無し |
| AC-I5 | actual keyboard clipboard paste/key/wheelと通常PTY再入力、既存118browser＋package回帰 |

## 未検証の穴（親へ引継ぎ）
子は全familyの受入ではない。親が01/02のFS/IO/実認可/HTTP証跡をactual両SDK/served Vueへ結び付け、全12AC、committed外部smokeと最終独立reviewで閉じる。他OS／実OS GUI／正式性能やT7残task/desktop、上位T8〜T13はこのscopeで受入しない。全通信遮断／WebRTC、OS sandbox、既知bearerの直接読出しや自身navigationの禁止は保証しない。

## 起動確認（committed独立target）
外部HEAD `e4956af26be820d02becfa5e2c530cf4af1e7cc8`、専用target、Node24.22.2のJS拡張とNode26.13.1のWeb runnerで6入口GO。現在の恒久24入口のうち、変更したartifact/SDK/NodeSDK/packageとproduction HTTP/TLS、T4対象2件を独立targetで再確認し、無関係な従来入口の既受入を理由なく反復しない。設定は一時的に外部worktreeの6入口へ絞り、finallyで元の24入口をexact bytes/SHA復元。元SHAと復元SHAとも `83e43ac1d4619a8fde4564355d537d4c9d0f8fc0296e7a3be1150bea0d223ca5`、外部tracked clean。provenanceはexternal-env.json。Node24で同caseを繰り返した数はuniqueへ加算しない。

```text
smoke: 20261117-native-extension-artifacts/03-sdk-browser
note: 起動確認は work 全体の性質なので、記録は親 20261117-native-extension-artifacts に刻みます
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && SODA_TEST_NODE=/home/asaomaro/.local/share/fnm/node-versions/v24.22.2/installation/bin/node ./scripts/smoke --artifacts
Rust artifact example: actual stdio; exact filesystem stamp; current main/view; known close; stale display version rejected; failed open status; clean EOF: pass
Node artifact example: actual stdio; exact filesystem stamp; current main/view; known close; stale display version rejected; failed open status; clean EOF: pass

Running 2 tests using 1 worker

(node:1193563) Warning: The 'NO_COLOR' env is ignored due to the 'FORCE_COLOR' env being set.
(Use `node --trace-warnings ...` to show where the warning was created)


[1/2] tests/artifacts-integration.spec.ts:25:44 › actual Rust artifact SDK displays large project HTML, isolates ordinary networking, closes and revokes
[2/2] tests/artifacts-integration.spec.ts:25:44 › actual Node artifact SDK displays large project HTML, isolates ordinary networking, closes and revokes
  2 passed (43.9s)
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && ./scripts/smoke --package-format

running 22 tests
......................
test result: ok. 22 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 1.04s


running 9 tests
.........
test result: ok. 9 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.09s


running 8 tests
........
test result: ok. 8 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s


running 13 tests
.............
test result: ok. 13 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.03s


running 7 tests
.......
test result: ok. 7 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s


running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s


running 11 tests
...........
test result: ok. 11 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s


running 4 tests
....
test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.07s


running 3 tests
...
test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.03s


running 6 tests
......
test result: ok. 6 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.03s


running 11 tests
...........
test result: ok. 11 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.24s


running 12 tests
............
test result: ok. 12 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 10.05s


running 5 tests
.....
test result: ok. 5 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.02s

native: actual SDK files, independent hashes, disabled install/update, explicit enable/disable/remove with retained data in both scopes passed
javascript: actual SDK files, independent hashes, disabled install/update, explicit enable/disable/remove with retained data in both scopes passed
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && ./scripts/smoke --server
native process smoke: serve/ready, CLI+HTTP+WebSocket login/session/state/logout/revocation, no-proxy, private current state, normal restart, offline rotation, duplicate ownership, SIGTERM, crash/restart, invalid nonoverwrite and LAN rejection: pass
native TLS process smoke passed: HTTPS/WSS, trust/hostname, Secure, CLI, revocation, bounded files, restart, stop, non-overwrite, authenticated native workspace/PTY lifecycle
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && ./scripts/smoke --sdk

running 7 tests
.......
test result: ok. 7 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s


running 6 tests
......
test result: ok. 6 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s


running 3 tests
...
test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s


running 6 tests
......
test result: ok. 6 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.02s


running 4 tests
....
test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s


running 14 tests
..............
test result: ok. 14 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.20s


running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

sdk: current NDJSON, explicit close with open stdin, actual process exit and permanent stdio claim passed

running 2 tests
..
test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 8.20s

$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && SODA_TEST_NODE=/home/asaomaro/.local/share/fnm/node-versions/v24.22.2/installation/bin/node ./scripts/smoke --node-sdk
✔ app call preserves typed immutable target and exact u64 without changing caller data (4.929677ms)
✔ app call rejects missing unknown alias duplicate and noncanonical identity (9.316159ms)
✔ app call enforces byte depth node key and object bounds (66.487664ms)
✔ public accessor never executes getters or proxy traps and validates current values again (0.678487ms)
✔ current host escaped strings and short float notation retain their original bounded wire sizes (11.506808ms)
✔ exact BigIntStats and negative subsecond epochs (2.171839ms)
✔ known reference open close preserves exact values and hides bearer diagnostics (1.666716ms)
✔ invalid selection is rejected before transport and getters are not evaluated (2.598891ms)
✔ strict reference rejects changed path lifetime and additional fields (1.076746ms)
✔ unknown result is never retried or converted to successful open (0.407858ms)
✔ standard values preserve Unicode, keys, i64/u64 and finite float bits (2.241147ms)
✔ duplicate decoded keys, nonstandard scalars, encoding and syntax fail without payload diagnostics (1.72693ms)
✔ outbound input rejects non-JSON values and never invokes getters, toJSON or proxy traps (4.474801ms)
✔ depth and node budgets stop before parsing invalid large tails (151.815532ms)
✔ directional exact byte budgets stay separate (310.679273ms)
✔ current hello is strict immutable metadata with user and project scope (2.60916ms)
✔ requests use fresh SDK UUIDs and replies preserve absent and explicit null (6.85758ms)
✔ current event shapes reject malformed data instead of treating it as a reply (0.66654ms)
✔ framing keeps split Unicode/CRLF bytes, blank rules and poison on partial EOF (0.986075ms)
✔ framing accepts its exact line limit and releases storage on overrun (38.56866ms)
✔ current closed preserves targets and accepts only native reasons (4.722186ms)
✔ current action preserves target operation and optional string data (1.71068ms)
✔ missing legacy alias unknown fields and bad target IDs fail (2.032425ms)
✔ display names actions times and string data have current bounds (84.652712ms)
✔ actual native parser and reply producer preserve Node values and SDK correlation IDs (21.783871ms)
✔ native host accepts the exact four-MiB request and produces an eight-MiB-minus-one reply (241.033649ms)
✔ a small hello arrives without filling 8192 bytes or ending the stream (8.831363ms)
✔ concurrent calls correlate reverse replies and distinguish absent, null and business errors (4.072975ms)
✔ queued Abort resists stopImmediatePropagation and removes only its own listener (1.479234ms)
✔ an admission exception settles the original promise without an orphan rejection or write (1.900446ms)
✔ sent Abort keeps eight tombstones, and a late reply frees only its own slot (5.241333ms)
✔ a blocked write leaves read and deadlines live and never emits expired or cancelled queued lines (103.161477ms)
✔ outgoing bytes include the blocked active writer while admission slots remain available (225.069178ms)
✔ a result arriving before the write callback never releases active bytes or replays the request (212.427701ms)
✔ normal EOF drains coalesced pane events then wakes an empty pending consumer (5.349592ms)
✔ required event overflow preserves existing data and returns the terminal fault once (1.191883ms)
✔ large pane replacement does not deadlock and required event byte overflow is explicit (163.399488ms)
✔ unknown and duplicate reply IDs are terminal and never complete another request (1.985937ms)
✔ truncated input, unexpected hello and nonadvertised events do not recover silently (1.516324ms)
✔ failed constructor closes owned streams and cleanup removes only SDK listeners (15.642611ms)
✔ shutdown observation timeout retains an unfinished write owner until its actual callback (5015.420413ms)
✔ ordinary stream IO errors become fixed Transport diagnostics and resolve outstanding calls as unknown (2.166917ms)
✔ one owned Duplex closes once and repeated completed calls release Abort subscriptions (2.614069ms)
✔ invalid transport mode or options reject before taking ownership (1.612003ms)
✔ a buffer produced synchronously by read(0) cannot exceed the observed input cap or publish hello first (3.179783ms)
✔ a synchronous producer during an empty-buffer pull cannot dispatch data beyond the observed cap (3.078363ms)
✔ actual process stdio close (84.919968ms)
✔ actual process stdio retry (89.906149ms)
✔ actual process stdio eof (69.464701ms)
✔ actual process stdio slow (5234.268325ms)
✔ actual process stdio broken (85.214113ms)
✔ actual process stdio worker (74.944364ms)
✔ actual process stdio unsupported (35.924192ms)
ℹ tests 53
ℹ suites 0
ℹ pass 53
ℹ fail 0
ℹ cancelled 0
ℹ skipped 0
ℹ todo 0
ℹ duration_ms 5866.923463
node-sdk: current NDJSON, explicit close with open stdin, actual process exit and permanent stdio claim passed

running 2 tests
..
test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 8.47s

$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && SODA_SERVER_BIN=/tmp/soda-native-live-external-omw5fkrr/worktree/target/release/soda pnpm --dir web exec playwright test browser.spec.ts registrations-browser.spec.ts -g "real 9, 32 and 64 panes|a full 64KiB current document"

Running 2 tests using 1 worker

(node:1205798) Warning: The 'NO_COLOR' env is ignored due to the 'FORCE_COLOR' env being set.
(Use `node --trace-warnings ...` to show where the warning was created)


[1/2] tests/browser.spec.ts:303:1 › real 9, 32 and 64 panes render individually and a slow tail retires before 63 paced unsubscriptions
[2/2] tests/registrations-browser.spec.ts:167:1 › a full 64KiB current document crosses the read envelope intact and every entry remains editable
  2 passed (34.1s)
smoke: pass (exit 0, 6 本)
```

## R2判定
215 uniqueの主要検証がPASS、failed0、skip0。初回全体回帰の2失敗はT4の観測寿命修理と限定再実行／committed外部再実行で解消。失敗rawと負対照は上記へ保持した。Core/actual runtimeの未結合項目は親で統合し、この子で全family／T7や他OS／正式性能を受入済みにしない。最終SDK all-targets clippy -D warnings、workspace fmt、Vue/tests型検査もPASS。

## 親R1からの差戻し修正
親外部--artifactsで、close直後GETが200から正しく失効中断されると本文を待つPlaywright APIがabortedで落ちた。rawは../test-result.md（試験専用secretのみ伏字）に保存し、親test sent_back後に子review/test/codingを逆順unapprove。実GET/大きな内容/中断の既受入は維持し、失効statusのpollだけ本文無しHEADへ変更した。test helperはtransport失敗も固定文でthrowし、URL/cookie入り例外診断を出さない。型検査PASS、実両SDKブラウザ2件ともHEAD変更後／固定診断追加後PASS（parent-r1-head-redacted-positive.log）。同じ2caseの再実行を215uniqueへ足さない。cross上限2のため新roundを捏造せず、差分は最終独立review R2と親cross R2で確認する。

## 親R1修正後のcommitted外部起動確認
独立target @3039c88、恒久--artifactsがGO。private状態で実SDK stdio2／current grant/HTTP/served Vue2がPASS。24configはfinally exact bytes/SHA83e43ac1d4619a8fde4564355d537d4c9d0f8fc0296e7a3be1150bea0d223ca5復元、外部tracked clean。新たなuniqueへ足さず215を維持する。

```text
smoke: 20261117-native-extension-artifacts/03-sdk-browser
note: 起動確認は work 全体の性質なので、記録は親 20261117-native-extension-artifacts に刻みます
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && ./scripts/smoke --artifacts
Rust artifact example: actual stdio; exact filesystem stamp; current main/view; known close; stale display version rejected; failed open status; clean EOF: pass
Node artifact example: actual stdio; exact filesystem stamp; current main/view; known close; stale display version rejected; failed open status; clean EOF: pass

Running 2 tests using 1 worker

(node:1255747) Warning: The 'NO_COLOR' env is ignored due to the 'FORCE_COLOR' env being set.
(Use `node --trace-warnings ...` to show where the warning was created)


[1/2] tests/artifacts-integration.spec.ts:31:44 › actual Rust artifact SDK displays large project HTML, isolates ordinary networking, closes and revokes
[2/2] tests/artifacts-integration.spec.ts:31:44 › actual Node artifact SDK displays large project HTML, isolates ordinary networking, closes and revokes
  2 passed (43.6s)
smoke: pass (exit 0)
```
