# テスト結果: 端末エンジンの早期メモリ比較

## 実行したもの
- cargo fmt -- --check、clippy --workspace --all-features --all-targets -- -D warnings、test --workspace --all-features、build --workspace --release --all-targets: pass。Rust242passed/0failed/0ignored、47suite（compile-fail doc test2件含む）。terminal内部表現は変更していない。
- python3 -m unittest discover -s tools/perf -p 'test_*.py' -v: 31passed/0failed。新規8testは不正観測/型・partial line timeout/EOF/不正JSON/collector失敗raw/pipe早期close/異常exit/GC ACK/phase統計/repetition不足重複/既存output保護を含む。
- 実Node/Rust release短いsmoke-r2: 8trial/12phase/24sample成功。1端末・2幅・空/5000履歴とGC/control/終了の実経路。
- 全比較: 72trial/108phase/540sample、失敗0、全子process exit0、全履歴数実観測。full-memory.json/full-memory.txt/measurement-audit.json。
- 原典head/clean/7source hash/bundle/mapと宣言hash（前workのgold採取宣言と同一）、生成plainJS artifactと候補artifactSHAをrootが照合。候補のbuild元c614989と測定時checkout HEADは別記録。
- T3 cleanup回帰: fix-only revert→狙ったruntime assertion failure→exact bytes/hash復旧→成功。negative-cleanup-fix-only.txt/t3-cleanup-negative.json/cleanup-positive.txt。

## 受け入れ基準ごとの判定
- AC1: pass — ソース/バイナリ/入力/環境のhash、実history/cursor/先頭行、GC・幅proxy・finite journalを記録。CLIが推測しない候補build証跡をrootで分離。
- AC2: pass — 空/5000history×1/9/32×6/11×新旧×3反復。Node natural/GC後を分離して全raw/median/min/max/RSS保存。計測失敗を成功へ集計しない。
- AC3: pass — 32履歴端末で候補約24〜26%増、保持表現最適化を次に実施。正式server/TUI/全体性能を未判定、親T3/T12未完了で維持。
- AC4: 検証中 — 重要taskchecks/cross/全体checks、外部13smoke+benchmark smoke、最終fresh context review/local着地を記録する。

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
