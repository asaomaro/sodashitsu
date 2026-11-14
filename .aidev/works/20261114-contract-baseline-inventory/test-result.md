# テスト結果: 契約・性能入力の準備

## 実行したもの
- Node output tests 4、Python compat validator tests 9、perf protocol tests 18、Linux collector tests 5: 合計36 passed / 0 failed / 0 skipped。
- WS285method/1140合成params、578入口、5既知証跡hash、590原本hashを検証。source再生成とperf入力再生成がbyte一致。
- Rustコード/Cargo/toolchainは810a53aから無変更。直前flow workの全48tests/clippy/release build合格を継承し、同一全体テストを重複実行しない。fmt --checkは再確認pass。
- 独立した作業フォルダでrelease buildと6入口smokeを実行（後節）。
- Linux collectorは所有するidle Python fixtureの3短期sampleで実読取を確認。これは製品benchmarkではない。

## 受け入れ基準ごとの判定
- AC1: pass — 原典75protocol moduleを隔離transpile、AST/runtimeの285key一致、1140cases。1033reject/107success、blocked0。
- AC2: pass — WS285/CLI113/docs54/HTTP9/local IPC1/upgrade1/保存candidate110/既知証跡5。未知のhandler意味はnull/unmapped。自動抽出限界をmanifest/docsに残す。
- AC3: pass（準備）— 既知5fixture/test-resultのhashとrowの1対1対応。formal条件/corpus/collector/validator/採取手順を固定。予備5秒/30秒をformal60秒/180秒へ流用しない。新旧比較の実施/合格は未完了。
- AC4: test範囲pass — 決定性/不正入力拒否/参照整合/独立点検/対象tests。最後のreviewと全体W0準備受入だけ後工程で反映する。

## 失敗の証跡
通常test工程のchecksは全合格。タスク点検による修正は、修正部分だけ戻すnegative controlで失敗を確認し、byte一致復元後pass。rawを以下へ保存する。

### negative-inventory-tools.txt

```text
## source-boundary
$ node --test --test-name-pattern=CLI rejects tools/compat/output.test.mjs
✖ CLI rejects a reference output before creating its parent (46.458821ms)
ℹ tests 1
ℹ suites 0
ℹ pass 0
ℹ fail 1
ℹ cancelled 0
ℹ skipped 0
ℹ todo 0
ℹ duration_ms 89.963727

✖ failing tests:

test at tools/compat/output.test.mjs:36:1
✖ CLI rejects a reference output before creating its parent (46.458821ms)
  AssertionError [ERR_ASSERTION]: Expected values to be strictly deep-equal:
  + actual - expected
  
  + [
  +   'new-parent'
  + ]
  - []
  
      at TestContext.<anonymous> (file:///workspaces/sodashiitsu-rust/tools/compat/output.test.mjs:44:10)
      at async Test.run (node:internal/test_runner/test:1409:7)
      at async startSubtestAfterBootstrap (node:internal/test_runner/harness:387:3) {
    generatedMessage: true,
    code: 'ERR_ASSERTION',
    actual: [ 'new-parent' ],
    expected: [],
    operator: 'deepStrictEqual',
    diff: 'simple'
  }

restored SHA256 39d73b5596a92decb6cffbceb4e7b8519c95e1c6def06690c611b859e2033f86

## backup-preservation
$ node --test --test-name-pattern=keep previous tools/compat/output.test.mjs
✖ keep previous output when both installation and restore fail (12.045654ms)
ℹ tests 1
ℹ suites 0
ℹ pass 0
ℹ fail 1
ℹ cancelled 0
ℹ skipped 0
ℹ todo 0
ℹ duration_ms 50.305025

✖ failing tests:

test at tools/compat/output.test.mjs:16:1
✖ keep previous output when both installation and restore fail (12.045654ms)
  AssertionError [ERR_ASSERTION]: Expected values to be strictly equal:
  
  0 !== 1
  
      at TestContext.<anonymous> (file:///workspaces/sodashiitsu-rust/tools/compat/output.test.mjs:22:94)
      at async Test.run (node:internal/test_runner/test:1409:7)
      at async startSubtestAfterBootstrap (node:internal/test_runner/harness:387:3) {
    generatedMessage: true,
    code: 'ERR_ASSERTION',
    actual: 0,
    expected: 1,
    operator: 'strictEqual',
    diff: 'simple'
  }

restored SHA256 26c675fcd16a65961402e9d1fbd5003e5e3f9b7a6541457bd529e3857baeece6

## expected-validation
$ python3 tools/compat/test_check.py CheckerTests.test_empty_expected_is_rejected CheckerTests.test_blocked_case_cannot_claim_captured
FF
======================================================================
FAIL: test_empty_expected_is_rejected (__main__.CheckerTests.test_empty_expected_is_rejected)
----------------------------------------------------------------------
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/tools/compat/test_check.py", line 31, in test_empty_expected_is_rejected
    self.assertNotEqual(self.run_check().returncode, 0)
AssertionError: 0 == 0

======================================================================
FAIL: test_blocked_case_cannot_claim_captured (__main__.CheckerTests.test_blocked_case_cannot_claim_captured)
----------------------------------------------------------------------
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/tools/compat/test_check.py", line 43, in test_blocked_case_cannot_claim_captured
    self.assertNotEqual(self.run_check().returncode, 0)
AssertionError: 0 == 0

----------------------------------------------------------------------
Ran 2 tests in 0.079s

FAILED (failures=2)

restored SHA256 66fa4e359c9e96f28dc9b4218aadbe4480924516f71c4313f0f98cd849ea0e30

## optimized-validation
$ python3 tools/compat/test_check.py CheckerTests.test_optimized_run_is_rejected
F
======================================================================
FAIL: test_optimized_run_is_rejected (__main__.CheckerTests.test_optimized_run_is_rejected)
----------------------------------------------------------------------
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/tools/compat/test_check.py", line 37, in test_optimized_run_is_rejected
    self.assertNotEqual(self.run_check(optimized=True).returncode, 0)
AssertionError: 0 == 0

----------------------------------------------------------------------
Ran 1 test in 0.100s

FAILED (failures=1)

restored SHA256 66fa4e359c9e96f28dc9b4218aadbe4480924516f71c4313f0f98cd849ea0e30
```

### negative-inventory-links.txt

```text
$ python3 tools/compat/test_check.py CheckerTests.test_missing_evidence_fixture_is_rejected CheckerTests.test_removing_all_evidence_rows_is_rejected
FF
======================================================================
FAIL: test_missing_evidence_fixture_is_rejected (__main__.CheckerTests.test_missing_evidence_fixture_is_rejected)
----------------------------------------------------------------------
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/tools/compat/test_check.py", line 51, in test_missing_evidence_fixture_is_rejected
    self.assertNotEqual(self.run_check().returncode, 0)
AssertionError: 0 == 0

======================================================================
FAIL: test_removing_all_evidence_rows_is_rejected (__main__.CheckerTests.test_removing_all_evidence_rows_is_rejected)
----------------------------------------------------------------------
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/tools/compat/test_check.py", line 61, in test_removing_all_evidence_rows_is_rejected
    self.assertNotEqual(self.run_check().returncode, 0)
AssertionError: 0 == 0

----------------------------------------------------------------------
Ran 2 tests in 0.114s

FAILED (failures=2)
```

### negative-inventory-perf.txt

```text
## fixed-schedule
$ python3 tools/perf/test_protocol.py ProtocolTests.test_idle_exact_schedule_and_no_burst_samples
F
======================================================================
FAIL: test_idle_exact_schedule_and_no_burst_samples (__main__.ProtocolTests.test_idle_exact_schedule_and_no_burst_samples)
----------------------------------------------------------------------
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/tools/perf/test_protocol.py", line 81, in test_idle_exact_schedule_and_no_burst_samples
    with self.assertRaises(ValueError): p.validate(record, conditions)
AssertionError: ValueError not raised

----------------------------------------------------------------------
Ran 1 test in 0.003s

FAILED (failures=1)

restored SHA256 6b277a80aeb4163d0932d2151ce21c7905840025b3cccb597fd60b52ac3f9ec6

## target-groups
$ python3 tools/perf/test_protocol.py ProtocolTests.test_wrong_roles_do_not_become_eligible
F
======================================================================
FAIL: test_wrong_roles_do_not_become_eligible (__main__.ProtocolTests.test_wrong_roles_do_not_become_eligible)
----------------------------------------------------------------------
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/tools/perf/test_protocol.py", line 85, in test_wrong_roles_do_not_become_eligible
    with self.assertRaises(ValueError): p.validate(record, conditions)
AssertionError: ValueError not raised

----------------------------------------------------------------------
Ran 1 test in 0.002s

FAILED (failures=1)

restored SHA256 6b277a80aeb4163d0932d2151ce21c7905840025b3cccb597fd60b52ac3f9ec6

## load-window
$ python3 tools/perf/test_protocol.py ProtocolTests.test_load_sample_window_must_cover_replay_and_drain
F
======================================================================
FAIL: test_load_sample_window_must_cover_replay_and_drain (__main__.ProtocolTests.test_load_sample_window_must_cover_replay_and_drain)
----------------------------------------------------------------------
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/tools/perf/test_protocol.py", line 95, in test_load_sample_window_must_cover_replay_and_drain
    with self.assertRaises(ValueError): p.validate(record, conditions)
AssertionError: ValueError not raised

----------------------------------------------------------------------
Ran 1 test in 0.003s

FAILED (failures=1)

restored SHA256 6b277a80aeb4163d0932d2151ce21c7905840025b3cccb597fd60b52ac3f9ec6

## typed-root
$ python3 tools/perf/test_protocol.py ProtocolTests.test_cli_wrong_root_has_exit_two
F
======================================================================
FAIL: test_cli_wrong_root_has_exit_two (__main__.ProtocolTests.test_cli_wrong_root_has_exit_two)
----------------------------------------------------------------------
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/tools/perf/test_protocol.py", line 110, in test_cli_wrong_root_has_exit_two
    self.assertEqual(result.returncode, 2)
AssertionError: 1 != 2

----------------------------------------------------------------------
Ran 1 test in 0.088s

FAILED (failures=1)

restored SHA256 6b277a80aeb4163d0932d2151ce21c7905840025b3cccb597fd60b52ac3f9ec6

## sampling-drift
$ python3 tools/perf/test_sample_linux.py SamplerTests.test_read_cost_does_not_accumulate_sampling_drift
F
======================================================================
FAIL: test_read_cost_does_not_accumulate_sampling_drift (__main__.SamplerTests.test_read_cost_does_not_accumulate_sampling_drift)
----------------------------------------------------------------------
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/tools/perf/test_sample_linux.py", line 56, in test_read_cost_does_not_accumulate_sampling_drift
    self.assertAlmostEqual(elapsed[0], 1100); self.assertAlmostEqual(elapsed[1], 2100)
                                              ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
AssertionError: 2199.9999999999995 != 2100 within 7 places (99.99999999999955 difference)

----------------------------------------------------------------------
Ran 1 test in 0.000s

FAILED (failures=1)

restored SHA256 714d1e42961a8152c58886dcbb1929088232c302b7925398f6844c1095df2080
```

## 未検証の穴（skip / 環境不足）
- serviceの応答/error/auth/event順序と各CLI実行・保存schema移植は未完了。capturedはparams validationだけ、verifiedは既知5証跡の限定範囲だけ。
- 保存file候補は外部agent記録/ログ文字列を含み得る。動的pathや委譲subcommand、別helper入口の完全網羅を断定しない。
- formal性能の新旧比較・30回startup/latency・30分安定性は未実施。corpus textケースだけで端末画像/IME等を実証しない。
- Windows/macOS collector実機は未検証。macOS PSS collectorは比較適格としない。条件validatorは物理採取を証明せず予算合格を返さない。
- 人間review/remote pushは未実施。local historyを保ち、全体作業を継続する。

## 起動確認（smoke）
作業フォルダ外detached worktreeにcommit f47d5efをcheckoutし、主workのaidevがmetricsを記録した。configへ付けた一時cdはbyte一致で復元。smoke snapshot/exit/targetDirはsmoke-environment.json。

```text
smoke: 20261114-contract-baseline-inventory
$ cd /tmp/soda-contracts-smoke-worktree-je8qvryt/worktree && ./scripts/smoke
smoke: release CLI file/hex, raw bytes, UTF-8/BOM and error contracts passed (9 invocations)
$ cd /tmp/soda-contracts-smoke-worktree-je8qvryt/worktree && ./scripts/smoke --lines
smoke: release line CLI, UTF-8/BOM, partial EOF and 4 MiB bounds passed (9 invocations)
$ cd /tmp/soda-contracts-smoke-worktree-je8qvryt/worktree && ./scripts/smoke --process
process smoke: 2 explicit runtimes, UTF-8, stderr and EOF cleanup passed
$ cd /tmp/soda-contracts-smoke-worktree-je8qvryt/worktree && ./scripts/smoke --launch
launch smoke: native, Node PATH resolution and legacy shell; environment, argv, NDJSON and EOF passed
launch smoke: native, Node PATH resolution and legacy shell; environment, argv, NDJSON and EOF passed
explicit custom runtime executed: True
$ cd /tmp/soda-contracts-smoke-worktree-je8qvryt/worktree && ./scripts/smoke --flow
flow smoke: 2 explicit runtimes, bounded queue, 600 notifications, dropped counts and EOF passed
$ cd /tmp/soda-contracts-smoke-worktree-je8qvryt/worktree && ./scripts/smoke --contracts
contracts: structure/manifest links/synthetic inputs passed (578 rows, 1140 cases)
performance protocol/corpus: regeneration matches
smoke: pass (exit 0, 6 本)
```

## 最終review修正のnegative control

```text
$ python3 tools/compat/test_check.py CheckerTests.test_missing_ws_fixture_or_fragment_is_rejected
F
======================================================================
FAIL: test_missing_ws_fixture_or_fragment_is_rejected (__main__.CheckerTests.test_missing_ws_fixture_or_fragment_is_rejected)
----------------------------------------------------------------------
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/tools/compat/test_check.py", line 67, in test_missing_ws_fixture_or_fragment_is_rejected
    self.assertNotEqual(self.run_check().returncode, 0)
AssertionError: 0 == 0

----------------------------------------------------------------------
Ran 1 test in 0.073s

FAILED (failures=1)

restored SHA256 c5f6280bdb6d4f515cb86b7ae55e0b6783b58ef8e5a7f029819ee357a558640b

$ python3 tools/perf/test_protocol.py ProtocolTests.test_stability_constant_workload_and_corpus_are_required ProtocolTests.test_stability_wrong_rate_or_duration_and_sampling_phase_rejected
FF
======================================================================
FAIL: test_stability_constant_workload_and_corpus_are_required (__main__.ProtocolTests.test_stability_constant_workload_and_corpus_are_required)
----------------------------------------------------------------------
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/tools/perf/test_protocol.py", line 123, in test_stability_constant_workload_and_corpus_are_required
    with self.assertRaises((ValueError, KeyError)): p.validate(changed, conditions)
AssertionError: (<class 'ValueError'>, <class 'KeyError'>) not raised

======================================================================
FAIL: test_stability_wrong_rate_or_duration_and_sampling_phase_rejected (__main__.ProtocolTests.test_stability_wrong_rate_or_duration_and_sampling_phase_rejected)
----------------------------------------------------------------------
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/tools/perf/test_protocol.py", line 128, in test_stability_wrong_rate_or_duration_and_sampling_phase_rejected
    with self.assertRaises(ValueError): p.validate(record, conditions)
AssertionError: ValueError not raised

----------------------------------------------------------------------
Ran 2 tests in 0.015s

FAILED (failures=2)

restored SHA256 992d5b0cde4c192e65305220c3095da8713500dee4884ca00d768208f3ec8be8

$ python3 tools/perf/test_protocol.py ProtocolTests.test_stability_sampling_phase_drift_with_same_duration_rejected
F
======================================================================
FAIL: test_stability_sampling_phase_drift_with_same_duration_rejected (__main__.ProtocolTests.test_stability_sampling_phase_drift_with_same_duration_rejected)
----------------------------------------------------------------------
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/tools/perf/test_protocol.py", line 140, in test_stability_sampling_phase_drift_with_same_duration_rejected
    with self.assertRaises(ValueError): p.validate(record, conditions)
AssertionError: ValueError not raised

----------------------------------------------------------------------
Ran 1 test in 0.005s

FAILED (failures=1)
```

## 修正後の起動確認
実装commit 8bf7676を外部worktreeへcheckoutし6本を再実行。コード/fixtureの作業差分なし、進捗文書だけ別途review対象。configはbyte一致復元。

```text
smoke: 20261114-contract-baseline-inventory
$ cd /tmp/soda-contracts-smoke-final-rucey3w2/worktree && ./scripts/smoke
smoke: release CLI file/hex, raw bytes, UTF-8/BOM and error contracts passed (9 invocations)
$ cd /tmp/soda-contracts-smoke-final-rucey3w2/worktree && ./scripts/smoke --lines
smoke: release line CLI, UTF-8/BOM, partial EOF and 4 MiB bounds passed (9 invocations)
$ cd /tmp/soda-contracts-smoke-final-rucey3w2/worktree && ./scripts/smoke --process
process smoke: 2 explicit runtimes, UTF-8, stderr and EOF cleanup passed
$ cd /tmp/soda-contracts-smoke-final-rucey3w2/worktree && ./scripts/smoke --launch
launch smoke: native, Node PATH resolution and legacy shell; environment, argv, NDJSON and EOF passed
launch smoke: native, Node PATH resolution and legacy shell; environment, argv, NDJSON and EOF passed
explicit custom runtime executed: True
$ cd /tmp/soda-contracts-smoke-final-rucey3w2/worktree && ./scripts/smoke --flow
flow smoke: 2 explicit runtimes, bounded queue, 600 notifications, dropped counts and EOF passed
$ cd /tmp/soda-contracts-smoke-final-rucey3w2/worktree && ./scripts/smoke --contracts
contracts: structure/manifest links/synthetic inputs passed (578 rows, 1140 cases)
performance protocol/corpus: regeneration matches
smoke: pass (exit 0, 6 本)
```

## 最終判定
AC1–AC4の準備範囲を通過。独立最終review should2件を追加commitで修正し再点検後0件。36tool tests/隔離smoke6本、元source590hashを確認。人間review未実施。
