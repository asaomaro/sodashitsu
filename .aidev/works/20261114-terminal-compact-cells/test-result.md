# テスト結果: compact Cell

## 実行したもの
- workspace fmt（--all無し）/clippy --all-features --all-targets -D warnings/test --all-features/default check/release --all-targets: pass。242passed/0failed/0ignored、47suite（compile-fail doc tests2件含む）。
- standalone owned kernel --lib --all-features: 142passed/0failed/0ignored（元132＋storage10）。未vendorのtests/ref.rsは含めていない。
- cell-check --lib: 3passed（元330semantic rows/clone COW/forged raw fieldsとinvalid values）。元47/92/133×2/50path、known差0、gold330はexact bytes不変。
- perf Python tests: 35passed/0failed。rich観測/ready CPU counter/paired role集計を含む。
- Miri strict: test-only storage10、production cell-check3（330rows）成功。production kernel142のAddressSanitizer/leak検査成功。通常テストと重複するinstrumented試行をunique testsへ重複計上しない。
- 実smoke: rich Node/Rust12trial、旧新paired8trial成功。
- 統合実測: paired48trial＋Node/new108trial、210phase/1050sample、失敗0、全child exit0。history32のPSS比は幅6/11とも約0.688で内部目標≤0.70を達成。
- root原典HEAD/clean/7source hash、kernel29file hash/patch/licenses、original fixturesとnative330goldの不変を確認。performance-audit/functional-source-auditと各rawを参照。

## 受け入れ基準ごとの判定
- AC1: pass — 32historyの旧Rust約525→新約361MiB（約31%減、両幅）、旧Nodeより小さくなった。paired反復/同じexample bytesで比較。
- AC2: pass — 133×2/50path/元47/92とserde330不変、default/opt-in/kernel142/既存facade・両buffer/resize/checkpoint/query/budgetsを検証。
- AC3: pass — private union/guard/Arc count/COW/全32flags/NoneSome/URI/marks/Weak/thread/unwind、logical serde/forged pointer fields拒否（無視してlogical値のみdecode）、Miri strict/ASAN/負対照で確認。
- AC4: pass — ASCII/richのPSS/RSS、Ready wallとCPUticksを旧新比較。Ready CPUは起動＋生成/parseで、正式load CPUではない。正式製品性能は未判定。
- AC5: 検証中 — 重要taskchecksとworkspace/owned audit通過。cross、外部13smoke/rich benchmark、fresh最終review/local着地を記録する。親T3は未完了。

## 失敗の証跡
T1新benchmarkのrich生成で二重escape、次に末尾印字spaceの観測条件を検出。JSON.stringifyと新旧共通の末尾space無し入力へ修正し12trial成功。既存機能fixtureを変更して失敗を隠していない。T3最初のcheckで不要になったGridCell import2件のwarningを削除してclippy成功。

以下は実行rawの全文。同名fileと失敗JSONを保持し、初期検証/negativeを最終成功へ書き換えていない。

### t1-rich-smoke.txt

```text
reference 1 6 empty 0 recorded
candidate 1 6 empty 0 recorded
reference 1 6 history 0 recorded
candidate 1 6 history 0 recorded
reference 1 6 rich 0 failed
preliminary engine comparison; not a formal product performance result
```

### t1-rich-smoke-r2.txt

```text
reference 1 6 empty 0 recorded
candidate 1 6 empty 0 recorded
reference 1 6 history 0 recorded
candidate 1 6 history 0 recorded
reference 1 6 rich 0 failed
preliminary engine comparison; not a formal product performance result
```

### negative-clone-retain.txt

```text

running 1 test
test term::cell::storage::tests::each_clone_releases_its_own_count ... FAILED

failures:

---- term::cell::storage::tests::each_clone_releases_its_own_count stdout ----

thread 'term::cell::storage::tests::each_clone_releases_its_own_count' (1001) panicked at src/term/cell/storage.rs:428:9:
assertion failed: weak.upgrade().is_some()
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
note: in Miri, you may have to set `MIRIFLAGS=-Zmiri-env-forward=RUST_BACKTRACE` for the environment variable to have an effect


failures:
    term::cell::storage::tests::each_clone_releases_its_own_count

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 141 filtered out; finished in 0.23s

    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.02s
     Running unittests src/lib.rs (target/miri-compact/miri/x86_64-unknown-linux-gnu/debug/build/alacritty_terminal/736456e683a3b24d/out/alacritty_terminal-736456e683a3b24d)
error: test failed, to rerun pass `--lib`
```

### negative-restore-extra.txt

```text

running 1 test
test restore_preserves_current_extended_data_and_releases_pending_wrap ... FAILED

failures:

---- restore_preserves_current_extended_data_and_releases_pending_wrap stdout ----

thread 'restore_preserves_current_extended_data_and_releases_pending_wrap' (3508692) panicked at crates/terminal/tests/kernel_compat.rs:141:9:
assertion `left == right` failed
  left: "https://example.test/a"
 right: "https://example.test/b"
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    restore_preserves_current_extended_data_and_releases_pending_wrap

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 5 filtered out; finished in 0.00s

   Compiling alacritty_terminal v0.26.0 (/workspaces/sodashiitsu-rust/third_party/alacritty_terminal)
warning: method `copy_extra_from` is never used
   --> third_party/alacritty_terminal/src/term/cell/storage.rs:268:28
    |
 84 | impl Cell {
    | --------- method in this implementation
...
268 |     pub(in crate::term) fn copy_extra_from(&mut self, source: &Self) {
    |                            ^^^^^^^^^^^^^^^
    |
    = note: `#[warn(dead_code)]` (part of `#[warn(unused)]`) on by default

   Compiling sodashitsu-terminal v0.1.0 (/workspaces/sodashiitsu-rust/crates/terminal)
warning: `alacritty_terminal` (lib) generated 1 warning
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.91s
     Running tests/kernel_compat.rs (target/debug/build/sodashitsu-terminal/ebe290c9879de91b/out/kernel_compat-ebe290c9879de91b)
error: test failed, to rerun pass `-p sodashitsu-terminal --test kernel_compat`
```

### negative-logical-high-flag.txt

```text

running 1 test
test tests::original_330_semantic_cells_round_trip_without_private_storage ... FAILED

failures:

---- tests::original_330_semantic_cells_round_trip_without_private_storage stdout ----

thread 'tests::original_330_semantic_cells_round_trip_without_private_storage' (3509468) panicked at src/lib.rs:18:13:
assertion `left == right` failed: "flag-bit-31"
  left: Object {"bg": Object {"Named": String("Background")}, "c": String(" "), "extra": Null, "fg": Object {"Named": String("Foreground")}, "flags": String("")}
 right: Object {"bg": Object {"Named": String("Background")}, "c": String(" "), "extra": Null, "fg": Object {"Named": String("Foreground")}, "flags": String("0x80000000")}
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    tests::original_330_semantic_cells_round_trip_without_private_storage

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 2 filtered out; finished in 0.01s

   Compiling alacritty_terminal v0.26.0 (/workspaces/sodashiitsu-rust/third_party/alacritty_terminal)
   Compiling sodashitsu-cell-check v0.0.0 (/workspaces/sodashiitsu-rust/tools/compat/terminal/cell-check)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.75s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-cell-check/945a8d19d78b5da9/out/sodashitsu_cell_check-945a8d19d78b5da9)
error: test failed, to rerun pass `--lib`
```

負対照のclone retain省略はMiri内の所有mutation controlで、前の製品bugではない。restore-extra/logical-high-flagは変更箇所だけを外し、対象runtime assertionで失敗→source exact bytes/hash復旧→対象positive成功を確認（t2-clone-negative.json/t3-negative-controls.json）。

## 起動確認（smoke）
committed product HEADを外部detached worktreeで実行する。既存13smokeと開発用rich benchmarkの実Node/Rust12trial/paired8trialを確認する。

## 未検証の穴（skip / 環境不足）
- server/TUI/live/実PTY/ConPTY/画像/ANSI wire/全OS・正式性能予算の完成は対象外。Root実利用state/pane/元repoは不変更。
- PSSはisolated processの比例配分でOS全体の解放可能RAMではない。finite journalも含む。CPUはReadyまでのstartup/construction/parseの10ms tick診断、formal idle/load/latencyや長時間安定性ではない。
- Linux/WSL2でMiri strict/ASAN。ASANは対象crate/依存をinstrumentし、stdは配布済みを使用。strict Miriも網羅証明ではなく実施した所有/serde/model caseの検査である。
- source Cellの内部field APIはowned forkで変更、Session/CellRef/製品wireは維持。native serdeを製品state移行の完成と読み替えない。
