# テスト結果: terminal attributes/modes

## 実行したもの
- T3: terminal20tests/clippy成功、default parser/native opt-in、row metadata serdeを検証。
- T4: terminal21tests/clippy成功、92case×2profile各87一致/5responses差、文字分割/checkpoint両buffer/history、部分mode parser/属性/reset/論理下線を検証。
- 92case原典全byte再採取一致、旧47case object不変、bundle/map/原典6source hash一致・frozen tracked clean。
- cargo fmt -- --check / clippy --workspace --all-features --all-targets --locked -- -D warnings / check --workspace --locked / build --workspace --all-features --all-targets --release --locked: pass。
- cargo test --workspace --all-features --locked: 227 passed / 0 failed / 0 ignored（44suites、compile-fail doctest2含む）。workspace-tests.txt。外部13smokeは後述。

## 受け入れ基準ごとの判定
- AC1: pass — 固定原典hash/commit、92case全byte再採取、旧47case不変。
- AC2: pass — blink/overline/OSC8論理下線、mode45、DECSTR/cursor restore等の実kernel/Session比較。
- AC3: pass（宣言範囲）— 92case×2profile、一括/文字分割/checkpoint復元、5query残差固定。full hidden state/ANSI/metadata/PTYは次work。
- AC4: pass — 依存license/manifest/source hash/patch/default callback、論理予算とnative cache/sizeofの限界を記録。
- AC5: checks pass — taskchecks/crossの機能指摘解消、workspace227件成功、外部13smoke成功。独立最終review R1指摘0で完了。

## 失敗の証跡
T3実装時にwrap rowの既存末尾cell依存、C0とINDの混同、およびRow layout固定swapを検出して修正。T4結線でwide内部placeholderのEXPLICIT_SPACE誤判定を検出して修正。実failure/負対照のraw logsを以下に保存する。fix-onlyで戻して再ビルドした3+2負対照は対象runtime assertionで失敗しexact bytes/hash復旧後にterminal全21件成功。

### negative-wrap-row-before.txt

```text
   Compiling sodashitsu-terminal v0.1.0 (/workspaces/sodashiitsu-rust/crates/terminal)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.66s
     Running tests/kernel_compat.rs (target/debug/build/sodashitsu-terminal/31eaea8280eabf91/out/kernel_compat-31eaea8280eabf91)

running 1 test
test reverse_wrap_survives_previous_row_edits ... FAILED

failures:

---- reverse_wrap_survives_previous_row_edits stdout ----

thread 'reverse_wrap_survives_previous_row_edits' (2693155) panicked at crates/terminal/tests/kernel_compat.rs:199:9:
assertion `left == right` failed: "edge-erase-wrapped-end"
  left: (1, 1)
 right: (7, 0)
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    reverse_wrap_survives_previous_row_edits

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 5 filtered out; finished in 0.07s

error: test failed, to rerun pass `-p sodashitsu-terminal --test kernel_compat`
```

### negative-wrap-lf-before.txt

```text
   Compiling alacritty_terminal v0.26.0 (/workspaces/sodashiitsu-rust/third_party/alacritty_terminal)
   Compiling sodashitsu-terminal v0.1.0 (/workspaces/sodashiitsu-rust/crates/terminal)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 2.39s
     Running tests/kernel_compat.rs (target/debug/build/sodashitsu-terminal/31eaea8280eabf91/out/kernel_compat-31eaea8280eabf91)

running 6 tests
test decstr_preserves_screen_and_cursor_but_resets_state_ris_keeps_opt_in ... ok
test attributes_and_sgr21_extend_only_explicit_opt_in ... ok
test reverse_wrap_respects_pending_wide_and_scroll_boundaries ... ok
test reverse_wrap_clears_marker_and_dirties_only_affected_rows ... ok
test restore_preserves_current_extended_data_and_releases_pending_wrap ... ok
test reverse_wrap_survives_previous_row_edits ... FAILED

failures:

---- reverse_wrap_survives_previous_row_edits stdout ----

thread 'reverse_wrap_survives_previous_row_edits' (2750558) panicked at crates/terminal/tests/kernel_compat.rs:213:9:
assertion `left == right` failed: "edge-wrap-hard-lf"
  left: (8, 0)
 right: (1, 1)
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    reverse_wrap_survives_previous_row_edits

test result: FAILED. 5 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.09s

error: test failed, to rerun pass `-p sodashitsu-terminal --test kernel_compat`
```

### negative-row-layout-before.txt

```text
   Compiling vte v0.15.0 (/workspaces/sodashiitsu-rust/third_party/vte)
   Compiling alacritty_terminal v0.26.0 (/workspaces/sodashiitsu-rust/third_party/alacritty_terminal)
   Compiling sodashitsu-terminal v0.1.0 (/workspaces/sodashiitsu-rust/crates/terminal)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 1.32s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-terminal/ce8df7f158182118/out/sodashitsu_terminal-ce8df7f158182118)

running 3 tests
test tests::budgets_preserve_grid_and_parser_state ... ok
test tests::event_byte_and_count_caps_are_sticky ... ok
test widths::tests::every_original_width_run_and_scalar_matches ... ok

test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.21s

     Running tests/compat.rs (target/debug/build/sodashitsu-terminal/249eefecbb47d14f/out/compat-249eefecbb47d14f)

running 2 tests
test profile_selection_and_ris_use_original_widths ... ok
test fixed_original_matrix_and_split_checkpoint_replay ... FAILED

failures:

---- fixed_original_matrix_and_split_checkpoint_replay stdout ----

thread 'fixed_original_matrix_and_split_checkpoint_replay' (2772410) panicked at third_party/alacritty_terminal/src/grid/storage.rs:154:9:
assertion `left == right` failed
  left: 40
 right: 32
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    fixed_original_matrix_and_split_checkpoint_replay

test result: FAILED. 1 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.04s

error: test failed, to rerun pass `-p sodashitsu-terminal --test compat`
```

### negative-row-marker.txt

```text
   Compiling alacritty_terminal v0.26.0 (/workspaces/sodashiitsu-rust/third_party/alacritty_terminal)
   Compiling sodashitsu-terminal v0.1.0 (/workspaces/sodashiitsu-rust/crates/terminal)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.93s
     Running tests/kernel_compat.rs (target/debug/build/sodashitsu-terminal/31eaea8280eabf91/out/kernel_compat-31eaea8280eabf91)

running 1 test
test reverse_wrap_survives_previous_row_edits ... FAILED

failures:

---- reverse_wrap_survives_previous_row_edits stdout ----

thread 'reverse_wrap_survives_previous_row_edits' (2770371) panicked at crates/terminal/tests/kernel_compat.rs:213:9:
assertion `left == right` failed: "edge-erase-wrapped-end"
  left: (1, 1)
 right: (7, 0)
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    reverse_wrap_survives_previous_row_edits

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 5 filtered out; finished in 0.13s

error: test failed, to rerun pass `-p sodashitsu-terminal --test kernel_compat`
```

### negative-explicit-space.txt

```text
   Compiling alacritty_terminal v0.26.0 (/workspaces/sodashiitsu-rust/third_party/alacritty_terminal)
   Compiling sodashitsu-terminal v0.1.0 (/workspaces/sodashiitsu-rust/crates/terminal)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.97s
     Running tests/kernel_compat.rs (target/debug/build/sodashitsu-terminal/31eaea8280eabf91/out/kernel_compat-31eaea8280eabf91)

running 1 test
test reverse_wrap_survives_previous_row_edits ... FAILED

failures:

---- reverse_wrap_survives_previous_row_edits stdout ----

thread 'reverse_wrap_survives_previous_row_edits' (2770870) panicked at crates/terminal/tests/kernel_compat.rs:213:9:
assertion `left == right` failed: "edge-write-wrapped-end"
  left: (7, 0)
 right: (8, 0)
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    reverse_wrap_survives_previous_row_edits

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 5 filtered out; finished in 0.08s

error: test failed, to rerun pass `-p sodashitsu-terminal --test kernel_compat`
```

### negative-c0-route.txt

```text
   Compiling vte v0.15.0 (/workspaces/sodashiitsu-rust/third_party/vte)
   Compiling alacritty_terminal v0.26.0 (/workspaces/sodashiitsu-rust/third_party/alacritty_terminal)
   Compiling sodashitsu-terminal v0.1.0 (/workspaces/sodashiitsu-rust/crates/terminal)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 1.35s
     Running tests/kernel_compat.rs (target/debug/build/sodashitsu-terminal/31eaea8280eabf91/out/kernel_compat-31eaea8280eabf91)

running 1 test
test reverse_wrap_survives_previous_row_edits ... FAILED

failures:

---- reverse_wrap_survives_previous_row_edits stdout ----

thread 'reverse_wrap_survives_previous_row_edits' (2771395) panicked at crates/terminal/tests/kernel_compat.rs:213:9:
assertion `left == right` failed: "edge-wrap-hard-lf"
  left: (8, 0)
 right: (1, 1)
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    reverse_wrap_survives_previous_row_edits

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 5 filtered out; finished in 0.08s

error: test failed, to rerun pass `-p sodashitsu-terminal --test kernel_compat`
```

### negative-wide-placeholder.txt

```text
   Compiling alacritty_terminal v0.26.0 (/workspaces/sodashiitsu-rust/third_party/alacritty_terminal)
   Compiling sodashitsu-terminal v0.1.0 (/workspaces/sodashiitsu-rust/crates/terminal)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.91s
     Running tests/compat.rs (target/debug/build/sodashitsu-terminal/249eefecbb47d14f/out/compat-249eefecbb47d14f)

running 1 test
test fixed_original_matrix_and_split_checkpoint_replay ... FAILED

failures:

---- fixed_original_matrix_and_split_checkpoint_replay stdout ----

thread 'fixed_original_matrix_and_split_checkpoint_replay' (2811990) panicked at crates/terminal/tests/compat.rs:143:13:
assertion `left == right` failed: native differences changed Mirror6/reverse-wide-gap
  left: Array [String("cells"), String("cursor")]
 right: Array []
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    fixed_original_matrix_and_split_checkpoint_replay

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 1 filtered out; finished in 0.17s

error: test failed, to rerun pass `-p sodashitsu-terminal --test compat`
```

## 起動確認（smoke）
外部detached worktree `/tmp/soda-attributes-external-is2pyx3e/worktree` の製品commit0285801から既存13入口を確認し成功。root設定はfinallyでexact bytes復旧（external-smoke-env.json）。既存--terminalを拡張したため新入口は無し。

```text
smoke: 20261114-terminal-attributes-modes
$ cd /tmp/soda-attributes-external-is2pyx3e/worktree && ./scripts/smoke
smoke: release CLI file/hex, raw bytes, UTF-8/BOM and error contracts passed (9 invocations)
$ cd /tmp/soda-attributes-external-is2pyx3e/worktree && ./scripts/smoke --lines
smoke: release line CLI, UTF-8/BOM, partial EOF and 4 MiB bounds passed (9 invocations)
$ cd /tmp/soda-attributes-external-is2pyx3e/worktree && ./scripts/smoke --process
process smoke: 2 explicit runtimes, UTF-8, stderr and EOF cleanup passed
$ cd /tmp/soda-attributes-external-is2pyx3e/worktree && ./scripts/smoke --launch
launch smoke: native, Node PATH resolution and legacy shell; environment, argv, NDJSON and EOF passed
launch smoke: native, Node PATH resolution and legacy shell; environment, argv, NDJSON and EOF passed
explicit custom runtime executed: True
$ cd /tmp/soda-attributes-external-is2pyx3e/worktree && ./scripts/smoke --flow
flow smoke: 2 explicit runtimes, bounded queue, 600 notifications, dropped counts and EOF passed
$ cd /tmp/soda-attributes-external-is2pyx3e/worktree && ./scripts/smoke --contracts
contracts: structure/manifest links/synthetic inputs passed (578 rows, 1140 cases)
performance protocol/corpus: regeneration matches
$ cd /tmp/soda-attributes-external-is2pyx3e/worktree && ./scripts/smoke --requests
request smoke: 2 explicit runtimes, UTF8/length/JSON/UTF16/reset/sticky-stop and cleanup passed
$ cd /tmp/soda-attributes-external-is2pyx3e/worktree && ./scripts/smoke --input
input smoke: 2 explicit runtimes, real line pacing, UTF8/sanitized/tail logs, EOF and stop during rate wait passed
$ cd /tmp/soda-attributes-external-is2pyx3e/worktree && ./scripts/smoke --persist
persistence_smoke: read/lock/replace/cancel/pending/cleanup passed
persistence_smoke: release two-process read/modify/write passed
$ cd /tmp/soda-attributes-external-is2pyx3e/worktree && ./scripts/smoke --config
config smoke: user/project/root/digest/approve/deny/revoke/disabled/reload/future preservation passed; no extension executed
$ cd /tmp/soda-attributes-external-is2pyx3e/worktree && ./scripts/smoke --json-boundary
JSON boundary smoke: 2 explicit runtimes, 90 replies/notifications, budget failure, bad-line reset, LF and cleanup passed
$ cd /tmp/soda-attributes-external-is2pyx3e/worktree && ./scripts/smoke --controller
controller smoke: 2 explicit runtimes; hello, panes, features, errors, restart, screen-only disable and shutdown passed
$ cd /tmp/soda-attributes-external-is2pyx3e/worktree && ./scripts/smoke --terminal
terminal smoke: 2 width profiles, buffers/history, resize, checkpoint/replay, reset, attributes, reverse wrap; native diagnostics only
smoke: pass (exit 0, 13 本)
```

## 未検証の穴（skip / 環境不足）
継続live/ANSI snapshot/history/query/metadata/images/PTY/OS実機/正式性能は親T3/T12の残作業。有限libraryの段階受入であり置換/全互換/削減率とは扱わない。

### negative-trailing-placeholder.txt

```text
   Compiling alacritty_terminal v0.26.0 (/workspaces/sodashiitsu-rust/third_party/alacritty_terminal)
   Compiling sodashitsu-terminal v0.1.0 (/workspaces/sodashiitsu-rust/crates/terminal)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.69s
     Running tests/compat.rs (target/debug/build/sodashitsu-terminal/249eefecbb47d14f/out/compat-249eefecbb47d14f)

running 1 test
test fixed_original_matrix_and_split_checkpoint_replay ... FAILED

failures:

---- fixed_original_matrix_and_split_checkpoint_replay stdout ----

thread 'fixed_original_matrix_and_split_checkpoint_replay' (2817641) panicked at crates/terminal/tests/compat.rs:143:13:
assertion `left == right` failed: native differences changed Mirror6/edge-wide-trailer-overwrite
  left: Array [String("cells"), String("cursor")]
 right: Array []
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    fixed_original_matrix_and_split_checkpoint_replay

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 1 filtered out; finished in 0.15s

error: test failed, to rerun pass `-p sodashitsu-terminal --test compat`
```
