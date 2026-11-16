# 検証記録: Node SDK

## T1
- Node24.22.2/26.13.1で各12試験、計24実行/12uniqueがpassed、failed0/skip0（t1-node24-test.txt / t1-node26-test-first.txt）。native現在parse_request/reply producerとのi64/u64/f64/negative-zero/Unicode/None-null/UUID往復と4MiB exact要求・8MiB−1応答を確認。
- private JSON/wire testsでduplicate decoded keys/UTF8/BOM/surrogate/不正syntax/depth/nodes/cycle/hole/customhook/Proxy・framer分割/CRLF/空白/部分EOF/poison/行境界・自動diagnostic非漏洩を確認。native peer build/workspace all-targets/test-support clippy・fmt/JS syntax check通過。
- Proxy guard/duplicate拒否/integer sourceの単一変異を各fresh Node processへ実importして負対照が失敗（t1-negative-*.txt）。pure ESMなので別生成build成果物は無く、node --check後に同sourceを新processで実行。元bytes/SHA256 `cbc510192deafa7801f6a74c9bb542a1c053fc8ade97081bf8168e31fbbe2fae`一致へ厳密復元しfresh import正対照通過（t1-positive-*.txt）。
- T2 Session / T3 stdioと型 / T4実server / T5正式受入は未検証。public入口は実装済みSdkErrorだけで、未実装factoryのstubは公開していない。

## T2 generic Session
- Node24.22.2/26.13.1各20試験passed、計40実行/20unique、failed0/skip0（t2-node24-test-final.txt / t2-node26-test-final.txt）。要求枠/送信byte/active callback、queued取消とsent tombstone、read/期限独立、event個数/byte/coalesce/EOF排出、generic actualclose/5秒Incompleteと後続closed、listener所有/異常を確認。型宣言strict検査はt2-types.txt。
- 受信capの最初の試験は修正前でもpassed（t2-negative-existing-read-buffer.txt）で、空buffer pull直後の不具合を捕まえなかった。通常readable開始前に既にbuffer生成されるため。hello後のpublic read(0)同期producerへ変更し、修正前に Missing expected rejection を確認（t2-negative-existing-pull-buffer.txt）。read(0)直後もcapを照合してdispatchを防いだ。
- 三つの単一保護変異をfresh Node24 processで構文確認→actual import実行。各negative failed、元bytes/SHA256 `d137515ca6cf130acd1618fdef2e94221c426227a7dc811e764c4c38f92adc9b`へ厳密復元してpositive passed。ESMに別build成果物はない。

### T2 raw negative: pull-cap
```text
✖ a synchronous producer during an empty-buffer pull cannot dispatch data beyond the observed cap (27.883726ms)
ℹ tests 1
ℹ suites 0
ℹ pass 0
ℹ fail 1
ℹ cancelled 0
ℹ skipped 0
ℹ todo 0
ℹ duration_ms 85.997274

✖ failing tests:

test at packages/extension-sdk/tests/session.test.mjs:210:1
✖ a synchronous producer during an empty-buffer pull cannot dispatch data beyond the observed cap (27.883726ms)
  AssertionError [ERR_ASSERTION]: Missing expected rejection.
      at process.processTicksAndRejections (node:internal/process/task_queues:104:5)
      at async TestContext.<anonymous> (file:///workspaces/sodashiitsu-rust/packages/extension-sdk/tests/session.test.mjs:217:5)
      at async Test.run (node:internal/test_runner/test:1409:7)
      at async startSubtestAfterBootstrap (node:internal/test_runner/harness:387:3) {
    generatedMessage: false,
    code: 'ERR_ASSERTION',
    actual: undefined,
    operator: 'rejects',
    diff: 'simple'
  }
```

### T2 raw negative: small-hello
```text
✖ a small hello arrives without filling 8192 bytes or ending the stream (501.741587ms)
ℹ tests 1
ℹ suites 0
ℹ pass 0
ℹ fail 1
ℹ cancelled 0
ℹ skipped 0
ℹ todo 0
ℹ duration_ms 559.597877

✖ failing tests:

test at packages/extension-sdk/tests/session.test.mjs:28:1
✖ a small hello arrives without filling 8192 bytes or ending the stream (501.741587ms)
  Error [SdkError]: extension SDK: TimedOutBeforeSend
      at #stop (file:///workspaces/sodashiitsu-rust/packages/extension-sdk/src/session.mjs:324:26)
      at file:///workspaces/sodashiitsu-rust/packages/extension-sdk/src/session.mjs:102:64
      at Timeout.<anonymous> (file:///workspaces/sodashiitsu-rust/packages/extension-sdk/src/session.mjs:111:13)
      at listOnTimeout (node:internal/timers:685:17)
      at process.processTimers (node:internal/timers:618:7)
```

### T2 raw negative: admission-promise
```text
✖ an admission exception settles the original promise without an orphan rejection or write (6.961673ms)
ℹ tests 1
ℹ suites 0
ℹ pass 0
ℹ fail 1
ℹ cancelled 0
ℹ skipped 0
ℹ todo 0
ℹ duration_ms 61.702664

✖ failing tests:

test at packages/extension-sdk/tests/session.test.mjs:59:1
✖ an admission exception settles the original promise without an orphan rejection or write (6.961673ms)
  Error [SdkError]: extension SDK: InvalidInput
      at #reject (file:///workspaces/sodashiitsu-rust/packages/extension-sdk/src/session.mjs:227:36)
      at #expire (file:///workspaces/sodashiitsu-rust/packages/extension-sdk/src/session.mjs:239:19)
      at Session.call (file:///workspaces/sodashiitsu-rust/packages/extension-sdk/src/session.mjs:216:32)
      at TestContext.<anonymous> (file:///workspaces/sodashiitsu-rust/packages/extension-sdk/tests/session.test.mjs:62:32)
      at async Test.run (node:internal/test_runner/test:1409:7)
      at async startSubtestAfterBootstrap (node:internal/test_runner/harness:387:3)
```

## T3 stdio / 作者型 / 実例
- Node24.22.2/26.13.1各39試験passed、計78実行/39unique、skip0/failed0（t3-node24-test.txt / t3-node26-test.txt）。内訳T1 codec12/T2generic20/T3実process7。open stdin自発終了、同時/複数import占有、validation失敗前/hello期限後の再試行、EOF、遅い2MiB stdoutと5秒Incomplete後のcallback/drain完了、実EPIPE、worker/非pipe Unsupported、listener復元とfd0/1が開いたままであることを確認。
- pure ESM observerを隔離HOME/minimalenv/cwdで実Node両版から起動し、実3要求/現在NDJSON/unsupported管理要求/明示close後の自然終了/永久claimを確認（t3-node24-pipe.txt / t3-node26-pipe.txt）。strict作者型検査t3-types.txt通過。
- stdio単一変異unref除去/成功claimの誤解放/失敗claim未解放を構文検査後fresh Node24 processへ実importし、各negative failed。元bytes/SHA256 `cecf17836120ecee46ebe61a5bb58d95fde9455f681c82b81cda690587b3f012`へ厳密復元しpositive passed。

### T3 raw negative: unref
```text
✖ actual process stdio close (12017.898164ms)
ℹ tests 1
ℹ suites 0
ℹ pass 0
ℹ fail 1
ℹ cancelled 0
ℹ skipped 0
ℹ todo 0
ℹ duration_ms 12060.250845

✖ failing tests:

test at packages/extension-sdk/tests/stdio.test.mjs:49:3
✖ actual process stdio close (12017.898164ms)
  AssertionError [ERR_ASSERTION]: {"event":"released","mode":"close"}
  
  
  'SIGKILL' !== null
  
      at run (file:///workspaces/sodashiitsu-rust/packages/extension-sdk/tests/stdio.test.mjs:36:12)
      at process.processTicksAndRejections (node:internal/process/task_queues:104:5)
      at async Test.run (node:internal/test_runner/test:1409:7)
      at async startSubtestAfterBootstrap (node:internal/test_runner/harness:387:3) {
    generatedMessage: false,
    code: 'ERR_ASSERTION',
    actual: 'SIGKILL',
    expected: null,
    operator: 'strictEqual',
    diff: 'simple'
  }
```

### T3 raw negative: permanent
```text
✖ actual process stdio close (5053.970427ms)
ℹ tests 1
ℹ suites 0
ℹ pass 0
ℹ fail 1
ℹ cancelled 0
ℹ skipped 0
ℹ todo 0
ℹ duration_ms 5101.962373

✖ failing tests:

test at packages/extension-sdk/tests/stdio.test.mjs:49:3
✖ actual process stdio close (5053.970427ms)
  AssertionError [ERR_ASSERTION]: node:internal/modules/run_main:107
      triggerUncaughtException(
      ^
  
  AssertionError [ERR_ASSERTION]: The validation function is expected to return "true". Received false
  
  Caught error:
  
  SdkError: extension SDK: TimedOutBeforeSend
      at process.processTicksAndRejections (node:internal/process/task_queues:104:5)
      at async file:///workspaces/sodashiitsu-rust/packages/extension-sdk/tests/fixtures/stdio.mjs:52:3 {
    generatedMessage: true,
    code: 'ERR_ASSERTION',
    actual: SdkError: extension SDK: TimedOutBeforeSend
        at #stop (file:///workspaces/sodashiitsu-rust/packages/extension-sdk/src/session.mjs:336:26)
        at file:///workspaces/sodashiitsu-rust/packages/extension-sdk/src/session.mjs:113:64
        at Timeout.<anonymous> (file:///workspaces/sodashiitsu-rust/packages/extension-sdk/src/session.mjs:122:13)
        at listOnTimeout (node:internal/timers:685:17)
        at process.processTimers (node:internal/timers:618:7),
    expected: [Function (anonymous)],
    operator: 'rejects',
    diff: 'simple'
  }
  
  Node.js v24.22.2
  
  
  1 !== 0
  
      at run (file:///workspaces/sodashiitsu-rust/packages/extension-sdk/tests/stdio.test.mjs:36:45)
      at process.processTicksAndRejections (node:internal/process/task_queues:104:5)
      at async Test.run (node:internal/test_runner/test:1409:7)
      at async startSubtestAfterBootstrap (node:internal/test_runner/harness:387:3) {
    generatedMessage: false,
    code: 'ERR_ASSERTION',
    actual: 1,
    expected: 0,
    operator: 'strictEqual',
    diff: 'simple'
  }
```

### T3 raw negative: retry
```text
✖ actual process stdio retry (75.90616ms)
ℹ tests 1
ℹ suites 0
ℹ pass 0
ℹ fail 1
ℹ cancelled 0
ℹ skipped 0
ℹ todo 0
ℹ duration_ms 123.606552

✖ failing tests:

test at packages/extension-sdk/tests/stdio.test.mjs:49:3
✖ actual process stdio retry (75.90616ms)
  AssertionError [ERR_ASSERTION]: {"event":"retry-ready"}
  file:///workspaces/sodashiitsu-rust/packages/extension-sdk/src/error.mjs:18
  export function fail(kind='Protocol'){throw new SdkError(kind);}
                                              ^
  
  SdkError: extension SDK: AlreadyClaimed
      at fail (file:///workspaces/sodashiitsu-rust/packages/extension-sdk/src/error.mjs:18:45)
      at stdio (file:///workspaces/sodashiitsu-rust/packages/extension-sdk/src/stdio.mjs:23:33)
      at file:///workspaces/sodashiitsu-rust/packages/extension-sdk/tests/fixtures/stdio.mjs:24:19
  
  Node.js v24.22.2
  
  
  1 !== 0
  
      at run (file:///workspaces/sodashiitsu-rust/packages/extension-sdk/tests/stdio.test.mjs:36:45)
      at process.processTicksAndRejections (node:internal/process/task_queues:104:5)
      at async Test.run (node:internal/test_runner/test:1409:7)
      at async startSubtestAfterBootstrap (node:internal/test_runner/harness:387:3) {
    generatedMessage: false,
    code: 'ERR_ASSERTION',
    actual: 1,
    expected: 0,
    operator: 'strictEqual',
    diff: 'simple'
  }
```

## T4 実server結合
- Node24.22.2/26.13.1で新実server2試験が各passed。userのNode/Rust SDK同時稼働、pane通知、restart/disable/enable・通常server再起動、projectの無grant拒否/実WSgrant承認/root限定/新digest再承認/revokeと子reapを確認。管理操作の初期fixtureは拒否statusを403と誤想定して400/401で失敗、rootが現在HTTP/lifecycleを直読し未知接続401へ修正。product変更はない。
- 恒久smokeを既存19を保持して--node-sdkを20本目へ追加。外部committed検証は正式testで実施する。生負対照Markdownの空白を改変しないscoped gitattributesを追加（T3commitのdiff --check指摘はraw空白のみ）。

### T4 fixture失敗の生出力: t4-node24-server-first.txt
```text
   Compiling sodashitsu-server v0.1.0 (/workspaces/sodashiitsu-rust/crates/server)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 2.48s
     Running tests/node_extension_sdk.rs (target/debug/build/sodashitsu-server/c2a1dc12e1475f18/out/node_extension_sdk-c2a1dc12e1475f18)

running 2 tests
test node_sdk_project_obeys_real_grant_approval_roots_new_digest_and_revocation ... FAILED
test node_and_rust_sdk_coexist_through_controls_and_normal_server_restart ... ok

failures:

---- node_sdk_project_obeys_real_grant_approval_roots_new_digest_and_revocation stdout ----

thread 'node_sdk_project_obeys_real_grant_approval_roots_new_digest_and_revocation' (421858) panicked at crates/server/tests/node_extension_sdk.rs:295:5:
assertion `left == right` failed
  left: 400
 right: 403
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    node_sdk_project_obeys_real_grant_approval_roots_new_digest_and_revocation

test result: FAILED. 1 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out; finished in 8.45s

error: test failed, to rerun pass `-p sodashitsu-server --test node_extension_sdk`
```

### T4 fixture失敗の生出力: t4-node24-server.txt
```text
   Compiling sodashitsu-server v0.1.0 (/workspaces/sodashiitsu-rust/crates/server)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 1.30s
     Running tests/node_extension_sdk.rs (target/debug/build/sodashitsu-server/c2a1dc12e1475f18/out/node_extension_sdk-c2a1dc12e1475f18)

running 2 tests
test node_sdk_project_obeys_real_grant_approval_roots_new_digest_and_revocation ... FAILED
test node_and_rust_sdk_coexist_through_controls_and_normal_server_restart ... ok

failures:

---- node_sdk_project_obeys_real_grant_approval_roots_new_digest_and_revocation stdout ----

thread 'node_sdk_project_obeys_real_grant_approval_roots_new_digest_and_revocation' (423188) panicked at crates/server/tests/node_extension_sdk.rs:296:5:
assertion `left == right` failed
  left: 401
 right: 403
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    node_sdk_project_obeys_real_grant_approval_roots_new_digest_and_revocation

test result: FAILED. 1 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out; finished in 8.60s

error: test failed, to rerun pass `-p sodashitsu-server --test node_extension_sdk`
```
