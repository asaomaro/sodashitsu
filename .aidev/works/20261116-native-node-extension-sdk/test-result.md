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

## 正式test / 受け入れ基準ごとの判定
- AC1: pass — 公開ESM/型とcodec12・Session20、native parse_request/reply往復でcurrent hello/標準値/None-null/ID/通知を確認。
- AC2: pass — active writer/8枠/8MiB/行4・8MiB/構造48・65536/event32・8MiBと入替・byte所有・逆圧を検証。解決済みPromiseはcaller所有と文書化。
- AC3: pass — queued/sent取消・期限・late tombstone・EOF/異常、共有close観測5秒とactual IO終端・listener/claimを通常streams/実pipeで確認。
- AC4: pass — 実Node/Rust observer同時登録、往復/unsupported/event/restart/子reapと通常server再起動2試験。
- AC5: pass — strict JSON/不正hello/unknown/duplicate/UTF8等を拒否し、自動diagnostics非漏洩と任意hook非実行を検証。旧reader/初回引継ぎ無し。
- AC6: pass — project pending/未知接続401/実WSgrant承認/root限定/新digest/revoke、user enable/disableで権限境界を検証。
- AC7: test部分pass — Node24/26各39+実server2、型/clippy/fmt、T1–T3/cross指摘0、committed外部20smoke passed。正式最終reviewは次工程で実施し結果をreview.mdへ追記する。
- AC8: pass — 作者手順/ESM型/実observer/登録・取消/終了/上限/OS制約を追加。親同期と次package/services継続はdeliverで記録。

## 起動確認（smoke）
- e920eef68aa46dfe8a60c4b89fd45c168435b2c0のcommitted別worktree/別targetで全20本passed、dirty無し。configを元bytes/SHA256 `595f7ecfd37597313d6368ff010161858d800da45bd3c8c750cfe161250813fb`へ厳密復元（external-env.json）。初回driver起動は不正な短いSHA引数でguardが拒否、config/build前で停止（external-driver-first.txt）。正しいfullSHAで実施した20本が正式結果。
- 数える自動試験は153unique/failed0/skip0: Node SDK39、Node実server2、Rust SDK26・Rust実server2、既存extensions23、topology4、Vue browser57。各独立smoke内assertionを件数へ水増ししない。Node26での39+2成功も別ログにあり、同一ケースは重複加算しない。source不変のVue unit/full workspace testを理由なく反復しない。
```text
smoke: 20261116-native-node-extension-sdk
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && CARGO_TARGET_DIR=/tmp/soda-native-live-external-omw5fkrr/worktree/target ./scripts/smoke --auth
native auth smoke: pass (production auth, fresh/login/cookie/save/restart/reset/logout)
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && CARGO_TARGET_DIR=/tmp/soda-native-live-external-omw5fkrr/worktree/target ./scripts/smoke --session
native session smoke: pass (fresh UUID/workspace/panes/split/group/focus/roundtrip/invalid-reference)
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && CARGO_TARGET_DIR=/tmp/soda-native-live-external-omw5fkrr/worktree/target ./scripts/smoke --frames
native frame smoke: pass (file/hex, raw bytes, UUID/Unicode/BOM/errors; 15 invocations)
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && CARGO_TARGET_DIR=/tmp/soda-native-live-external-omw5fkrr/worktree/target ./scripts/smoke --lines
native line smoke: pass (CRLF/BOM/invalid/partial/overflow/recovery; 7 invocations)
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && CARGO_TARGET_DIR=/tmp/soda-native-live-external-omw5fkrr/worktree/target ./scripts/smoke --streams
native streams smoke: pass (UTF8/CRLF/BOM/chunk/overflow/recovery/logs/sanitize/EOF)
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && CARGO_TARGET_DIR=/tmp/soda-native-live-external-omw5fkrr/worktree/target ./scripts/smoke --json
native JSON smoke: pass (standard Value/UTF8/integer/f64/roundtrip/duplicate/node/output limits)
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && CARGO_TARGET_DIR=/tmp/soda-native-live-external-omw5fkrr/worktree/target ./scripts/smoke --rpc
native RPC smoke: pass (owned values/integer/Unicode/reply/notification/queue/limits/reset/stop)
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && CARGO_TARGET_DIR=/tmp/soda-native-live-external-omw5fkrr/worktree/target ./scripts/smoke --state
native extension state smoke: pass (current schema/keys/roundtrip/enable/retention/strict reject)
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && CARGO_TARGET_DIR=/tmp/soda-native-live-external-omw5fkrr/worktree/target ./scripts/smoke --registration
native registration smoke: pass (Node/native argv/main-view/views/permissions/defaults/roundtrip/strict reject)
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && CARGO_TARGET_DIR=/tmp/soda-native-live-external-omw5fkrr/worktree/target ./scripts/smoke --trust
native trust smoke: pass (fingerprint/scope/key/approve/deny/previous/roundtrip/revoke/current schema)
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && CARGO_TARGET_DIR=/tmp/soda-native-live-external-omw5fkrr/worktree/target ./scripts/smoke --config
config smoke: user/project/root/digest/approve/deny/revoke/disabled/reload/future preservation; versioned add/replace/remove/conflict/no-op/missing-project/empty-document passed; no extension executed
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && CARGO_TARGET_DIR=/tmp/soda-native-live-external-omw5fkrr/worktree/target ./scripts/smoke --controller
controller smoke: 2 explicit runtimes; hello, panes, features, errors, restart, screen-only disable and shutdown passed
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && CARGO_TARGET_DIR=/tmp/soda-native-live-external-omw5fkrr/worktree/target ./scripts/smoke --launch
launch smoke: native, Node PATH resolution and explicit_shell shell; environment, argv, NDJSON and EOF passed
launch smoke: native, Node PATH resolution and explicit_shell shell; environment, argv, NDJSON and EOF passed
explicit custom runtime executed: True
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && CARGO_TARGET_DIR=/tmp/soda-native-live-external-omw5fkrr/worktree/target ./scripts/smoke --terminal
native terminal smoke: Unicode, buffers/history, checkpoint/reset, owner/replica, complete strings, typed hints, real metrics/status and erase; finite session only
native live PTY smoke passed: Unicode/raw bytes, unique query owner, resize, backpressure/resume, idle synchronized deadline, exit/paused stop and all FD cleanup
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && CARGO_TARGET_DIR=/tmp/soda-native-live-external-omw5fkrr/worktree/target ./scripts/smoke --server
native process smoke: serve/ready, CLI+HTTP+WebSocket login/session/state/logout/revocation, no-proxy, private current state, normal restart, offline rotation, duplicate ownership, SIGTERM, crash/restart, invalid nonoverwrite and LAN rejection: pass
native TLS process smoke passed: HTTPS/WSS, trust/hostname, Secure, CLI, revocation, bounded files, restart, stop, non-overwrite, authenticated native workspace/PTY lifecycle
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && CARGO_TARGET_DIR=/tmp/soda-native-live-external-omw5fkrr/worktree/target ./scripts/smoke --extensions

running 7 tests
.......
test result: ok. 7 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 4.10s


running 10 tests
..........
test result: ok. 10 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 4.24s


running 6 tests
......
test result: ok. 6 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 8.56s

$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && CARGO_TARGET_DIR=/tmp/soda-native-live-external-omw5fkrr/worktree/target ./scripts/smoke --web

Running 57 tests using 1 worker

(node:461656) Warning: The 'NO_COLOR' env is ignored due to the 'FORCE_COLOR' env being set.
(Use `node --trace-warnings ...` to show where the warning was created)


[1/57] tests/browser.spec.ts:8:1 › login, cancel, shell, native Unicode/IME/clipboard, focus and narrow geometry
[2/57] tests/browser.spec.ts:34:1 › stop/cancel/new run/delete and normal restart keep UUIDs without adopting a process
[3/57] tests/browser.spec.ts:46:1 › network reconnect gets a new connection and never replays an old input batch
[4/57] tests/browser.spec.ts:55:1 › malformed current frames stop input until explicit reconnect; logout revokes the other tab
[5/57] tests/browser.spec.ts:64:1 › failed start and oversized paste are visible failures without an implicit fallback
[6/57] tests/browser.spec.ts:71:1 › actual VT history, attributes, alternate screen and enhanced input reach the same raw process
[7/57] tests/browser.spec.ts:110:1 › repeated subscription failures stop automatic reconnect after six attempts
[8/57] tests/browser.spec.ts:117:1 › keyboard alone reaches dialogs, pane selection, history and copy after process exit
[9/57] tests/browser.spec.ts:127:1 › a pending first commit keeps select-all disabled and never focuses an unpainted terminal
[10/57] tests/browser.spec.ts:136:1 › malformed native wide-cell layout closes without rendering or ACK
[11/57] tests/browser.spec.ts:145:1 › workspace tabs add, split, name, reorder and close real panes
[12/57] tests/browser.spec.ts:167:1 › a delayed created pane deleted by another client never leaves the browser on a missing selection
[13/57] tests/browser.spec.ts:180:1 › a delayed add result preserves a manually focused inactive tab after closing the pending dialog
[14/57] tests/browser.spec.ts:191:1 › keyboard alone manages tabs and panes in a narrow viewport without leaking UI keys
[15/57] tests/browser.spec.ts:205:1 › stale dialog targets and malformed topology replies stay visible without retargeting a pane
[16/57] tests/browser.spec.ts:218:1 › a failed late reply keeps a different tab focus and never resends an accepted add
[17/57] tests/browser.spec.ts:227:1 › closing a tab rechecks a changed confirmation set before sending any close
[18/57] tests/browser.spec.ts:238:1 › the server rejects an unseen changed close set before any pane exits and the UI asks again
[19/57] tests/browser.spec.ts:252:1 › a delayed native close event cannot clear a newly reopened confirmation
[20/57] tests/browser.spec.ts:260:1 › nested panes retain their own output, splitter preview cancels, and zoom restores running panes
[21/57] tests/browser.spec.ts:302:1 › real 9, 32 and 64 panes render individually and a slow tail retires before 63 paced unsubscriptions
[22/57] tests/browser.spec.ts:351:1 › a delayed pane status and first paint preserve a newer keyboard focus on an inactive tab
[23/57] tests/browser.spec.ts:364:1 › a hidden status HTTP read aborts before it can block another panes in-flight unsubscribe
[24/57] tests/browser.spec.ts:386:1 › pane mouse and paste ownership survives remote focus, remote zoom and narrow keyboard selection
[25/57] tests/browser.spec.ts:410:1 › a delayed zoom reply keeps a later keyboard focus on an inactive tab
[26/57] tests/browser.spec.ts:422:1 › closing the selected pane retains the surviving terminal widget and its input ownership
[27/57] tests/browser.spec.ts:434:1 › an accepted resize reports its original pane and run after switching tabs
[28/57] tests/extensions-browser.spec.ts:15:1 › actual Rust and Node peers expose full current registration, logs and explicit saved controls
[29/57] tests/extensions-browser.spec.ts:31:1 › project decisions confirm the actual root and complete JSON, and enabling does not approve it
[30/57] tests/extensions-browser.spec.ts:43:1 › modal traps keyboard, stops observations on close and stays within a 390px viewport
[31/57] tests/extensions-browser.spec.ts:59:1 › an accepted change survives close and reopen without replay or a late focus steal
[32/57] tests/extensions-browser.spec.ts:69:1 › closing an unsubmitted confirmation discards it while retaining no change request
[33/57] tests/extensions-browser.spec.ts:77:1 › returning from details restores the same registration button
[34/57] tests/extensions-browser.spec.ts:82:1 › periodic observation does not repeatedly fetch full registration JSON
[35/57] tests/extensions-browser.spec.ts:89:1 › a changed digest invalidates confirmation and removal falls back to the manager heading
[36/57] tests/extensions-browser.spec.ts:100:1 › a renewed real connection reads a known accepted result after a lost HTTP reply without replay
[37/57] tests/extensions-browser.spec.ts:115:1 › closing a pending registration read aborts it and ignores the late reply after reopen
[38/57] tests/extensions-browser.spec.ts:124:1 › session revocation clears private candidates and operation results from the UI
[39/57] tests/extensions-browser.spec.ts:133:1 › dismissing a completed result retains a keyboard focus inside the modal
[40/57] tests/extensions-browser.spec.ts:139:1 › keyboard alone selects, reads logs, cancels, confirms and returns without leaking PTY input
[41/57] tests/registrations-browser.spec.ts:18:1 › actual Rust and Node registrations save through the UI, preserve complete fields and order, remove and restart
[42/57] tests/registrations-browser.spec.ts:36:1 › project registration shows the resolved destination and still needs separate approval
[43/57] tests/registrations-browser.spec.ts:48:1 › manual source changes conflict without overwrite or replay and retain the submitted input for copying
[44/57] tests/registrations-browser.spec.ts:57:1 › duplicate keys reach native validation unchanged and a malformed source is never repaired by the UI
[45/57] tests/registrations-browser.spec.ts:65:1 › an accepted edit survives close, reopen and lost reply with only known-ID reads and no late focus steal
[46/57] tests/registrations-browser.spec.ts:72:1 › keyboard cancellation, narrow layout and text input stay inside the editor without PTY keys
[47/57] tests/registrations-browser.spec.ts:82:1 › connection renewal keeps a copyable draft but invalidates its old source and never rebinds a new version
[48/57] tests/registrations-browser.spec.ts:93:1 › a closed pending source read is aborted and cannot overwrite a later draft or steal focus
[49/57] tests/registrations-browser.spec.ts:101:1 › automatic result reads stop cumulatively at thirty across reopening and manual reads never restart them
[50/57] tests/registrations-browser.spec.ts:114:1 › session revocation removes private draft and retained registration outcomes before a new login
[51/57] tests/registrations-browser.spec.ts:121:1 › acknowledging a result or discarding a draft leaves keyboard focus inside the editor
[52/57] tests/registrations-browser.spec.ts:127:1 › a manual result read keeps focus inside while its button is disabled and the reply is delayed
[53/57] tests/registrations-browser.spec.ts:134:1 › connection loss during confirmation returns to a disabled copyable draft with focus still inside
[54/57] tests/registrations-browser.spec.ts:142:1 › changing the destination discards an unsubmitted confirmation and read never creates the missing project folder
[55/57] tests/registrations-browser.spec.ts:149:1 › saving identical current content reports no change and preserves original file bytes and permissions
[56/57] tests/registrations-browser.spec.ts:154:1 › a full 64KiB current document crosses the read envelope intact and every entry remains editable
[57/57] tests/registrations-browser.spec.ts:160:1 › one full document-sized entry remains editable when pretty printing would exceed the raw input limit
  57 passed (4.3m)
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && CARGO_TARGET_DIR=/tmp/soda-native-live-external-omw5fkrr/worktree/target ./scripts/smoke --topology

running 4 tests
....
test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 1.00s

$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && CARGO_TARGET_DIR=/tmp/soda-native-live-external-omw5fkrr/worktree/target ./scripts/smoke --sdk

running 7 tests
.......
test result: ok. 7 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s


running 6 tests
......
test result: ok. 6 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.03s


running 13 tests
.............
test result: ok. 13 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.15s


running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

sdk: current NDJSON, explicit close with open stdin, actual process exit and permanent stdio claim passed

running 2 tests
..
test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 8.23s

$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && CARGO_TARGET_DIR=/tmp/soda-native-live-external-omw5fkrr/worktree/target ./scripts/smoke --node-sdk
✔ standard values preserve Unicode, keys, i64/u64 and finite float bits (2.503774ms)
✔ duplicate decoded keys, nonstandard scalars, encoding and syntax fail without payload diagnostics (1.431065ms)
✔ outbound input rejects non-JSON values and never invokes getters, toJSON or proxy traps (0.628133ms)
✔ depth and node budgets stop before parsing invalid large tails (142.206307ms)
✔ directional exact byte budgets stay separate (288.489925ms)
✔ current hello is strict immutable metadata with user and project scope (9.892048ms)
✔ requests use fresh SDK UUIDs and replies preserve absent and explicit null (1.877696ms)
✔ current event shapes reject malformed data instead of treating it as a reply (0.394032ms)
✔ framing keeps split Unicode/CRLF bytes, blank rules and poison on partial EOF (1.045489ms)
✔ framing accepts its exact line limit and releases storage on overrun (41.167194ms)
✔ actual native parser and reply producer preserve Node values and SDK correlation IDs (14.772297ms)
✔ native host accepts the exact four-MiB request and produces an eight-MiB-minus-one reply (246.17054ms)
✔ a small hello arrives without filling 8192 bytes or ending the stream (10.816178ms)
✔ concurrent calls correlate reverse replies and distinguish absent, null and business errors (4.542474ms)
✔ queued Abort resists stopImmediatePropagation and removes only its own listener (1.698699ms)
✔ an admission exception settles the original promise without an orphan rejection or write (1.860894ms)
✔ sent Abort keeps eight tombstones, and a late reply frees only its own slot (6.056488ms)
✔ a blocked write leaves read and deadlines live and never emits expired or cancelled queued lines (105.656368ms)
✔ outgoing bytes include the blocked active writer while admission slots remain available (224.370654ms)
✔ a result arriving before the write callback never releases active bytes or replays the request (197.508249ms)
✔ normal EOF drains coalesced pane events then wakes an empty pending consumer (5.6291ms)
✔ required event overflow preserves existing data and returns the terminal fault once (1.280642ms)
✔ large pane replacement does not deadlock and required event byte overflow is explicit (258.964074ms)
✔ unknown and duplicate reply IDs are terminal and never complete another request (2.081119ms)
✔ truncated input, unexpected hello and nonadvertised events do not recover silently (1.335455ms)
✔ failed constructor closes owned streams and cleanup removes only SDK listeners (11.736657ms)
✔ shutdown observation timeout retains an unfinished write owner until its actual callback (5015.096698ms)
✔ ordinary stream IO errors become fixed Transport diagnostics and resolve outstanding calls as unknown (2.456607ms)
✔ one owned Duplex closes once and repeated completed calls release Abort subscriptions (2.813409ms)
✔ invalid transport mode or options reject before taking ownership (0.413108ms)
✔ a buffer produced synchronously by read(0) cannot exceed the observed input cap or publish hello first (3.201179ms)
✔ a synchronous producer during an empty-buffer pull cannot dispatch data beyond the observed cap (2.985032ms)
✔ actual process stdio close (62.33382ms)
✔ actual process stdio retry (96.473359ms)
✔ actual process stdio eof (66.527904ms)
✔ actual process stdio slow (5152.512871ms)
✔ actual process stdio broken (83.083106ms)
✔ actual process stdio worker (69.600413ms)
✔ actual process stdio unsupported (34.595982ms)
ℹ tests 39
ℹ suites 0
ℹ pass 39
ℹ fail 0
ℹ cancelled 0
ℹ skipped 0
ℹ todo 0
ℹ duration_ms 5938.893536
node-sdk: current NDJSON, explicit close with open stdin, actual process exit and permanent stdio claim passed

running 2 tests
..
test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 8.44s

smoke: pass (exit 0, 20 本)
```

## 未検証の穴（skip / 環境不足）
- 本workのGNU Linux/Node24.22.2・26.13.1受入はskip0。他OS/TTY/fileのstdioはUnsupportedであり製品の他OS受入を意味しない。正式PSS/RSS/CPU/latency、package導入/公開、業務service routing/残UIは親で未完了。
- test工程で新しい失敗・差し戻しは発生していない。実装中のfixture失敗/初回cap非捕捉・負対照の生出力は上の節とraw filesを保持。

- AC7最終補完: node_sdk_final fresh review R1指摘0件、修正差し戻し無し。AC8親同期をdeliverへ同梱し、current package/servicesへ継続する。
