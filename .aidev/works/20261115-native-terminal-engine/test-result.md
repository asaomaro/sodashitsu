# 検証: native terminal engine

## T1
- terminal current native suite 34件成功（lib3/engine6/metadata6/parser4/width3/role5/session7）。旧oracle不使用。
- 全workspace/all-features/all-targets compile成功。初回lib test constructor引数不足を修正して再検証。
- clippy -D warnings、workspace fmt成功。初回collapsible-if修正済み。
- vendor compact Cell storage所有9件成功、no-serde kernel compile成功、隔離manifestのVTE no_std+ansi compile成功。旧EXPLICIT_SPACEが残ったtestのみOVERLINEへ直接更新。unsafe/provenance/COW/Row safe swapを保持。
- current product source旧API監査は削除対象のsymbolなし（test名のjs_trim言及だけは「trimしない」の記述）。未使用包括tools/hashpatch/fixture整理は次leaf。
- taskcheck T1 R1 must1（Above line=1境界）、R2ゼロ。各結果を修正前にCLI記録。
- 正式製品/live/他OS/性能未検証。T2 release/probeとT3外部smoke/fresh finalは後続。

## pixel乗算: fix-only負対照とexact復元

u32積だけを元u16積へ戻し再build→101。別build/testを並行しない。finallyでexact bytes復元+SHA、再build同じ試験0。

```text
   Compiling alacritty_terminal v0.26.0 (/workspaces/sodashiitsu-rust/third_party/alacritty_terminal)
   Compiling sodashitsu-terminal v0.1.0 (/workspaces/sodashiitsu-rust/crates/terminal)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.86s
     Running tests/native_engine.rs (target/debug/build/sodashitsu-terminal/5e99967115491597/out/native_engine-5e99967115491597)

running 1 test
test real_pixel_metrics_use_wide_arithmetic_and_resize_tracks_geometry ... FAILED

failures:

---- real_pixel_metrics_use_wide_arithmetic_and_resize_tracks_geometry stdout ----

thread 'real_pixel_metrics_use_wide_arithmetic_and_resize_tracks_geometry' (809098) panicked at third_party/alacritty_terminal/src/term/mod.rs:2373:25:
attempt to multiply with overflow
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    real_pixel_metrics_use_wide_arithmetic_and_resize_tracks_geometry

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 4 filtered out; finished in 0.00s

error: test failed, to rerun pass `-p sodashitsu-terminal --test native_engine`
```

復元証跡:

```text
exact bytes restored
SHA256 a2bb30c9bcbe6d92bb19939bbaf65f689d65b9ae6c7e32ef59b5c7a5979fc1fc
```

## CSI 1 J: fix-only負対照とexact復元

修正条件line>0だけをline>1へ戻し再build→101。finally exact bytes復元+SHA、再build同じ試験0。

```text
   Compiling alacritty_terminal v0.26.0 (/workspaces/sodashiitsu-rust/third_party/alacritty_terminal)
   Compiling sodashitsu-terminal v0.1.0 (/workspaces/sodashiitsu-rust/crates/terminal)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.84s
     Running tests/native_engine.rs (target/debug/build/sodashitsu-terminal/5e99967115491597/out/native_engine-5e99967115491597)

running 1 test
test erase_above_includes_first_row_when_cursor_is_on_second_row ... FAILED

failures:

---- erase_above_includes_first_row_when_cursor_is_on_second_row stdout ----

thread 'erase_above_includes_first_row_when_cursor_is_on_second_row' (817335) panicked at crates/terminal/tests/native_engine.rs:17:5:
assertion `left == right` failed
  left: 'A'
 right: ' '
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    erase_above_includes_first_row_when_cursor_is_on_second_row

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 5 filtered out; finished in 0.00s

error: test failed, to rerun pass `-p sodashitsu-terminal --test native_engine`
```

復元証跡:

```text
exact bytes restored
SHA256 c395787e208d4a862c3927b97211478042ccc87e0f15c0dd4607fdcd57e9d234
```

## T2 production/静的検査
- release terminal_smoke成功。完全string/ST途中checkpoint、typed progress、実pixel/scheme/status、erase境界も実行。
- release engine_memoryのempty/history/richを隔離子processで起動し、各exit0/schema2/native幅/firstLine/history0または5000を確認（t2-native-probes.json）。正式性能測定ではない。
- workspace fmt/diff check成功。cross R1should1（OSC BEL説明）を修正、R2ゼロ。
