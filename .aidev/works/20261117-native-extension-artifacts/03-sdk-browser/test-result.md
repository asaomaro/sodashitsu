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
