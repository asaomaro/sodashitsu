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
