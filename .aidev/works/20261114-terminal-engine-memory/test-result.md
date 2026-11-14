# テスト結果: 端末エンジンの早期メモリ比較

## 実行したもの
- cargo fmt -- --check、clippy --workspace --all-features --all-targets -- -D warnings、test --workspace --all-features、build --workspace --release --all-targets: pass。Rust242passed/0failed/0ignored、47suite（compile-fail doc test2件含む）。terminal内部表現は変更していない。
- python3 -m unittest discover -s tools/perf -p 'test_*.py' -v: 32passed/0failed。新規9testは不正観測/型・partial line timeout/EOF/不正JSON/collector失敗raw/pipe早期close/異常exit/GC ACK/phase統計/repetition不足重複/既存output保護を含む。
- 実Node/Rust release短いsmoke-r2: 8trial/12phase/24sample成功。1端末・2幅・空/5000履歴とGC/control/終了の実経路。
- 全比較: 72trial/108phase/540sample、失敗0、全子process exit0、全履歴数実観測。full-memory.json/full-memory.txt/measurement-audit.json。
- 原典head/clean/7source hash/bundle/mapと宣言hash（前workのgold採取宣言と同一）、生成plainJS artifactと候補artifactSHAをrootが照合。候補のbuild元c614989と測定時checkout HEADは別記録。
- T3 cleanup回帰: fix-only revert→狙ったruntime assertion failure→exact bytes/hash復旧→成功。negative-cleanup-fix-only.txt/t3-cleanup-negative.json/cleanup-positive.txt。

## 受け入れ基準ごとの判定
- AC1: pass — ソース/バイナリ/入力/環境のhash、実history/cursor/先頭行、GC・幅proxy・finite journalを記録。CLIが推測しない候補build証跡をrootで分離。
- AC2: pass — 空/5000history×1/9/32×6/11×新旧×3反復。Node natural/GC後を分離して全raw/median/min/max/RSS保存。計測失敗を成功へ集計しない。
- AC3: pass — 32履歴端末で候補約24〜26%増、保持表現最適化を次に実施。正式server/TUI/全体性能を未判定、親T3/T12未完了で維持。
- AC4: 検証範囲pass — 重要taskchecks/cross/全体checks、外部13smoke+benchmark smokeを通過。最終fresh context review R1should1修正/R2指摘0を通過してlocal着地する。

## 失敗の証跡
T2初回clippyのnever_loop、次のcollapsible_ifを構文修正し成功。T3のpipe close失敗をテストとfix-only負対照で再現し修正。原典guardの拒否は意図した負テストで元repoへの書込は無い。生出力は下記と同名fileに全文保持。

### t2-initial-clippy.txt

```text
    Checking sodashitsu-terminal v0.1.0 (/workspaces/sodashiitsu-rust/crates/terminal)
error: this loop never actually loops
  --> crates/terminal/examples/engine_memory.rs:57:5
   |
57 | /     for line in io::stdin().lock().lines() {
58 | |         if line? == "exit" {
59 | |             break;
...  |
62 | |     }
   | |_____^
   |
   = help: for further information visit https://rust-lang.github.io/rust-clippy/rust-1.100.0/index.html#never_loop
   = note: `#[deny(clippy::never_loop)]` on by default
help: if you need the first element of the iterator, try writing
   |
57 -     for line in io::stdin().lock().lines() {
57 +     if let Some(line) = io::stdin().lock().lines().next() {
   |

error: could not compile `sodashitsu-terminal` (example "engine_memory") due to 1 previous error
```

### t2-second-clippy.txt

```text
    Checking sodashitsu-terminal v0.1.0 (/workspaces/sodashiitsu-rust/crates/terminal)
error: this `if` statement can be collapsed
  --> crates/terminal/examples/engine_memory.rs:57:5
   |
57 | /     if let Some(line) = io::stdin().lock().lines().next() {
58 | |         if line? != "exit" {
59 | |             return Err("invalid control".into());
60 | |         }
61 | |     }
   | |_____^
   |
   = help: for further information visit https://rust-lang.github.io/rust-clippy/rust-1.100.0/index.html#collapsible_if
   = note: `-D clippy::collapsible-if` implied by `-D warnings`
   = help: to override `-D warnings` add `#[allow(clippy::collapsible_if)]`
help: collapse nested if block
   |
57 ~     if let Some(line) = io::stdin().lock().lines().next()
58 ~         && line? != "exit" {
59 |             return Err("invalid control".into());
60 ~         }
   |

error: could not compile `sodashitsu-terminal` (example "engine_memory") due to 1 previous error
```

### negative-closed-stdin.txt

```text
test_closed_child_stdin_cannot_erase_ready_and_collector_evidence (test_terminal_engine_memory.RunnerTests.test_closed_child_stdin_cannot_erase_ready_and_collector_evidence) ... /workspaces/sodashiitsu-rust/tools/perf/test_terminal_engine_memory.py:68: ResourceWarning: unclosed file <_io.BufferedReader name=6>
  pass
ResourceWarning: Enable tracemalloc to get the object allocation traceback
FAIL

======================================================================
FAIL: test_closed_child_stdin_cannot_erase_ready_and_collector_evidence (test_terminal_engine_memory.RunnerTests.test_closed_child_stdin_cannot_erase_ready_and_collector_evidence)
----------------------------------------------------------------------
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/tools/perf/test_terminal_engine_memory.py", line 69, in test_closed_child_stdin_cannot_erase_ready_and_collector_evidence
    self.assertIsNotNone(result, 'cleanup must not erase a failed trial record')
AssertionError: unexpectedly None : cleanup must not erase a failed trial record

----------------------------------------------------------------------
Ran 1 test in 0.014s

FAILED (failures=1)
```

### negative-cleanup-fix-only.txt

```text
test_closed_child_stdin_cannot_erase_ready_and_collector_evidence (test_terminal_engine_memory.RunnerTests.test_closed_child_stdin_cannot_erase_ready_and_collector_evidence) ... /workspaces/sodashiitsu-rust/tools/perf/test_terminal_engine_memory.py:68: ResourceWarning: unclosed file <_io.BufferedReader name=6>
  pass
ResourceWarning: Enable tracemalloc to get the object allocation traceback
FAIL

======================================================================
FAIL: test_closed_child_stdin_cannot_erase_ready_and_collector_evidence (test_terminal_engine_memory.RunnerTests.test_closed_child_stdin_cannot_erase_ready_and_collector_evidence)
----------------------------------------------------------------------
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/tools/perf/test_terminal_engine_memory.py", line 69, in test_closed_child_stdin_cannot_erase_ready_and_collector_evidence
    self.assertIsNotNone(result, 'cleanup must not erase a failed trial record')
AssertionError: unexpectedly None : cleanup must not erase a failed trial record

----------------------------------------------------------------------
Ran 1 test in 0.013s

FAILED (failures=1)
```

## 起動確認（smoke）
committed product HEADの外部detached worktreeで既存13smokeと、新しい開発用benchmarkの実Node/Rust --smokeを実施する。benchmarkは製品CLI入口を増やさず、専用example/toolとして別起動する。

```text
smoke: 20261114-terminal-engine-memory
$ cd /tmp/soda-engine-external-rrijo0d2/worktree && ./scripts/smoke
smoke: release CLI file/hex, raw bytes, UTF-8/BOM and error contracts passed (9 invocations)
$ cd /tmp/soda-engine-external-rrijo0d2/worktree && ./scripts/smoke --lines
smoke: release line CLI, UTF-8/BOM, partial EOF and 4 MiB bounds passed (9 invocations)
$ cd /tmp/soda-engine-external-rrijo0d2/worktree && ./scripts/smoke --process
process smoke: 2 explicit runtimes, UTF-8, stderr and EOF cleanup passed
$ cd /tmp/soda-engine-external-rrijo0d2/worktree && ./scripts/smoke --launch
launch smoke: native, Node PATH resolution and legacy shell; environment, argv, NDJSON and EOF passed
launch smoke: native, Node PATH resolution and legacy shell; environment, argv, NDJSON and EOF passed
explicit custom runtime executed: True
$ cd /tmp/soda-engine-external-rrijo0d2/worktree && ./scripts/smoke --flow
flow smoke: 2 explicit runtimes, bounded queue, 600 notifications, dropped counts and EOF passed
$ cd /tmp/soda-engine-external-rrijo0d2/worktree && ./scripts/smoke --contracts
contracts: structure/manifest links/synthetic inputs passed (578 rows, 1140 cases)
performance protocol/corpus: regeneration matches
$ cd /tmp/soda-engine-external-rrijo0d2/worktree && ./scripts/smoke --requests
request smoke: 2 explicit runtimes, UTF8/length/JSON/UTF16/reset/sticky-stop and cleanup passed
$ cd /tmp/soda-engine-external-rrijo0d2/worktree && ./scripts/smoke --input
input smoke: 2 explicit runtimes, real line pacing, UTF8/sanitized/tail logs, EOF and stop during rate wait passed
$ cd /tmp/soda-engine-external-rrijo0d2/worktree && ./scripts/smoke --persist
persistence_smoke: read/lock/replace/cancel/pending/cleanup passed
persistence_smoke: release two-process read/modify/write passed
$ cd /tmp/soda-engine-external-rrijo0d2/worktree && ./scripts/smoke --config
config smoke: user/project/root/digest/approve/deny/revoke/disabled/reload/future preservation passed; no extension executed
$ cd /tmp/soda-engine-external-rrijo0d2/worktree && ./scripts/smoke --json-boundary
JSON boundary smoke: 2 explicit runtimes, 90 replies/notifications, budget failure, bad-line reset, LF and cleanup passed
$ cd /tmp/soda-engine-external-rrijo0d2/worktree && ./scripts/smoke --controller
controller smoke: 2 explicit runtimes; hello, panes, features, errors, restart, screen-only disable and shutdown passed
$ cd /tmp/soda-engine-external-rrijo0d2/worktree && ./scripts/smoke --terminal
terminal smoke: 2 width profiles, buffers/history, resize, checkpoint/replay, reset, attributes, reverse wrap, compatible queries/metadata/context notifications; finite adoption only
smoke: pass (exit 0, 13 本)
```

benchmarkの追加起動確認:

```text
   Compiling sodashitsu-terminal v0.1.0 (/tmp/soda-engine-external-rrijo0d2/worktree/crates/terminal)
    Finished `release` profile [optimized] target(s) in 2.93s
reference 1 6 empty 0 recorded
candidate 1 6 empty 0 recorded
reference 1 6 history 0 recorded
candidate 1 6 history 0 recorded
reference 1 11 empty 0 recorded
candidate 1 11 empty 0 recorded
reference 1 11 history 0 recorded
candidate 1 11 history 0 recorded
preliminary engine comparison; not a formal product performance result
```

環境はexternal-smoke-env.json。committed5fa683eの外部detached worktree、root設定exact bytes復旧、benchmark8trial成功。

## 未検証の穴（skip / 環境不足）
- 正式性能protocol（60秒warmup/180秒×3）、製品server/TUI renderer/PTY/Node拡張/Python/desktop/WebView/OS実機/CPU負荷/遅延/30分安定性は範囲外。削減目標は未判定。
- 履歴入力は各sessionへ732000byteを一度のwriteで投入したASCII単体で、通常PTYのchunk配信、結合文字/画像/多数のURL等へ一般化しない。profile11はheadless幅proxy。
- candidateはfinite journal込み。Node GC後が常に最小とは限らずnaturalも併記した。sizeofからPSSへ変換していない。

依存provenance cross修正: Unicode11Addonもentry hash/versionへ含め、3packageを測定開始前に検証。改変addon拒否のfix-only負対照（negative-dependency-guard.txt）とexact bytes復旧/成功を確認。既存72trialのchild bytesは不変のため反復測定を重複実行していない。

```text
test_changed_width_addon_is_rejected_before_launch_or_result_creation (test_terminal_engine_memory.RunnerTests.test_changed_width_addon_is_rejected_before_launch_or_result_creation) ... FAIL

======================================================================
FAIL: test_changed_width_addon_is_rejected_before_launch_or_result_creation (test_terminal_engine_memory.RunnerTests.test_changed_width_addon_is_rejected_before_launch_or_result_creation)
----------------------------------------------------------------------
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/tools/perf/test_terminal_engine_memory.py", line 137, in test_changed_width_addon_is_rejected_before_launch_or_result_creation
    self.assertIn('dependency artifact differs', result.stderr)
AssertionError: 'dependency artifact differs' not found in ''

----------------------------------------------------------------------
Ran 1 test in 0.077s

FAILED (failures=1)
```

## 最終review R1修正の検証

旧entryを残すsymlink切替fixtureで、production loader helperの直接entry固定を検証。新childは旧artifactとloader行が変わるので別hashで記録し、3package entry/hashと原典宣言は同じとrootが確認。Rust code/既存smoke入口には変更がないため全体の再実行は省き、32perf tests/新8trial実smokeと外部benchmarkで修正範囲を検証する。

```text
test_pinned_imports_keep_measured_artifacts_when_package_links_change (test_terminal_engine_memory.RunnerTests.test_pinned_imports_keep_measured_artifacts_when_package_links_change) ... FAIL

======================================================================
FAIL: test_pinned_imports_keep_measured_artifacts_when_package_links_change (test_terminal_engine_memory.RunnerTests.test_pinned_imports_keep_measured_artifacts_when_package_links_change)
----------------------------------------------------------------------
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/tools/perf/test_terminal_engine_memory.py", line 166, in test_pinned_imports_keep_measured_artifacts_when_package_links_change
    self.assertEqual(output.strip(), 'a a', 'changed package links must not change measured artifacts')
AssertionError: 'b b' != 'a a'
- b b
+ a a
 : changed package links must not change measured artifacts

----------------------------------------------------------------------
Ran 1 test in 0.048s

FAILED (failures=1)
```

修正後の外部committed0e11322 worktreeで新generator/child/supervisorの8trialを実行し全成功。候補は元の実測artifactを保持したものを使用。環境external-review-fix-env.json、既存13smokeは製品入口に影響しないため前5fa683eの成功を再利用。

```text
reference engine prepared; compiler process must exit before measurement
reference 1 6 empty 0 recorded
candidate 1 6 empty 0 recorded
reference 1 6 history 0 recorded
candidate 1 6 history 0 recorded
reference 1 11 empty 0 recorded
candidate 1 11 empty 0 recorded
reference 1 11 history 0 recorded
candidate 1 11 history 0 recorded
preliminary engine comparison; not a formal product performance result
```
