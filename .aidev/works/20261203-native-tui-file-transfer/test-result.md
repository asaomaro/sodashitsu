# 検証記録：通常TUIのファイル転送

## 現在の状態

T1の実装準備後、全作者STOPしてroot検証を開始した。まだT1完了でもwork受入でもない。T2の操作結線とT3の実利用/正式起動は未実装・未検証。

## T1初回検証

1862 inputs SHA `7995d2ff613ad07615929e086901882b091725c7d1f55d2bda8c442192b6fbd5` を固定。root cargo fmt 6.052秒、fmt -- --check 6.496秒通過。cargo test --release --locked -p sodashitsu-tui --lib は25.345秒exit101でcompile失敗し、試験は未実行。file_source.rsの同期Cursor試験でRead/AsyncReadExtの同名readが曖昧となった。これは負対照でも実assert失敗でもない。実行後source全入力不変を確認し、同期Readを明示して再検証する。既存vendor/graph warningは無関係の修正へ広げない。

[失敗の全生出力](evidence/t1-tui-tests-v1.log)・[実行記録](evidence/t1-tui-tests-v1.json)。

```text
   Compiling sodashitsu-protocol v0.1.0 (/workspaces/sodashiitsu-rust/crates/protocol)
   Compiling sodashitsu-domain v0.1.0 (/workspaces/sodashiitsu-rust/crates/domain)
warning: unused import: `STANDARD`
 --> third_party/alacritty_terminal/src/term/kitty_graphics.rs:5:69
  |
5 |     engine::general_purpose::{GeneralPurpose, GeneralPurposeConfig, STANDARD},
  |                                                                     ^^^^^^^^
  |
  = note: `#[warn(unused_imports)]` (part of `#[warn(unused)]`) on by default

warning: `alacritty_terminal` (lib) generated 1 warning (run `cargo fix --lib -p alacritty_terminal` to apply 1 suggestion)
   Compiling sodashitsu-schedules v0.1.0 (/workspaces/sodashiitsu-rust/crates/schedules)
   Compiling sodashitsu-workspace-files v0.1.0 (/workspaces/sodashiitsu-rust/crates/workspace-files)
   Compiling sodashitsu-machines v0.1.0 (/workspaces/sodashiitsu-rust/crates/machines)
   Compiling sodashitsu-management-client v0.1.0 (/workspaces/sodashiitsu-rust/crates/management-client)
   Compiling sodashitsu-tui v0.1.0 (/workspaces/sodashiitsu-rust/crates/tui)
error[E0034]: multiple applicable items in scope
   --> crates/tui/src/file_source.rs:570:24
    |
570 |                 self.0.read(&mut buf[..len])
    |                        ^^^^ multiple `read` found
    |
    = note: candidate #1 is defined in an impl of the trait `tokio::io::AsyncReadExt` for the type `R`
    = note: candidate #2 is defined in an impl of the trait `std::io::Read` for the type `std::io::Cursor<T>`
help: disambiguate the method for candidate #1
    |
570 -                 self.0.read(&mut buf[..len])
570 +                 tokio::io::AsyncReadExt::read(&mut self.0, &mut buf[..len])
    |
help: disambiguate the method for candidate #2
    |
570 -                 self.0.read(&mut buf[..len])
570 +                 std::io::Read::read(&mut self.0, &mut buf[..len])
    |

warning: value assigned to `witness` is never read
   --> crates/tui/src/view/tab/graph/window.rs:303:25
    |
303 |                         witness = None; gesture = None;
    |                         ^^^^^^^^^^^^^^ this value is reassigned later and never used
...
335 |                         witness = self.publish_window(scope, target, snapshot, geometry)?;
    |                         ----------------------------------------------------------------- `witness` is overwritten here before the previous value is read
    |
    = note: `#[warn(unused_assignments)]` (part of `#[warn(unused)]`) on by default

warning: value assigned to `decision` is never read
   --> crates/tui/src/view/tab/graph/window.rs:185:28
    |
185 | ...let mut decision = Outcome::Back("Window closed");
    |                       ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^ this value is reassigned later and never used
...
278 | ...        _ = sleep_until(frame_deadline), if first_frame || projection.has_pending() => { decision = Outcome::Back("Pane projecti...
    |                                                                                             -------- `decision` is overwritten here before the previous value is read

For more information about this error, try `rustc --explain E0034`.
warning: `sodashitsu-tui` (lib test) generated 2 warnings
error: could not compile `sodashitsu-tui` (lib test) due to 1 previous error; 2 warnings emitted
```

## T1修正候補v2・確定結果

rootが同期Read呼出を明示し整形5.958秒、fmt check5.658秒通過。1862 inputs SHA `d1735d91f8c6ec63510baf9f158a62b75f8561f2da2fdfad6bcb65637a521afe` を固定し、関連TUI lib全体 **329/329通過**（release compile込み50.180秒、試験2.47秒）。旧318件に新規11件。実WSで退役file返信が通常input/frameを奪わないこと、親の部分pipe受信後の再poll、sourceFD/上限とbodyの早期終了、file固有の保存不明を確認した。実配布sodaの子プロセスや利用経路の受入とはしない。実行後source全入力一致を確認し、同じ修正test binaryを保存した。

[試験](evidence/t1-tui-tests-v2.json)・[全生ログ](evidence/t1-tui-tests-v2.log)・[保存binary](evidence/t1-fixed-tests-v2.json)。独立Terra taskcheck R1は `CHECK: ok` / `FINDINGS: 0`、CLI report済み。root初稿点検の内容はprimary-notesへ分離し、独立指摘件数へ加算しない。作者の未計画探索最終申告4件（rustix API、HTTP handler、WS file reply code、projectionのevent名）。

T2で操作と一生涯source owner、20秒・SSH112chunks/sの進行と入力を結線する。T3で実通常両起動/local/SSH/256MiB/子の回収、旧通常負対照と同じ保存済み配布正例、別worktree正式smokeを行う。

## T2初回候補v1（未通過）

全作者STOP後root整形4.895秒、fmt check5.901秒通過。1863 inputs SHA `0619d643b18ebff71c6b716cb8d33f1000d753e1dd88e81dad06c42fa875658f` を固定。関連TUI337件はcompile成功後 **336通過/1失敗**（54.789秒、試験2.44秒）。既存のremote機器優先noticeの先頭に新files案内を付け、既存の重要な表示順を壊した実assert失敗。期待値を緩めず製品の優先順を直す。実行後全source inputs不変。T2は未完了、失敗を無視して受入にしない。[全生ログ](evidence/t2-tui-tests-v1.log)・[記録](evidence/t2-tui-tests-v1.json)。

実行の失敗部分：
```text

---- view::tab::machine::ownership_tests::same_target_new_realm_requires_new_frame_and_ack_and_discards_old_input stdout ----

thread 'view::tab::machine::ownership_tests::same_target_new_realm_requires_new_frame_and_ack_and_discards_old_input' (2554278) panicked at crates/tui/src/view/tab/machine/ownership_tests.rs:403:5:
assertion failed: viewer.heading().starts_with("unavailable on remote machine / ")
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    view::tab::machine::ownership_tests::same_target_new_realm_requires_new_frame_and_ack_and_discards_old_input

test result: FAILED. 336 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out; finished in 2.44s

error: test failed, to rerun pass `-p sodashitsu-tui --lib`
```

## T2修正候補v2・確定結果

作者STOP後root整形6.173秒、fmt check7.435秒通過。1863 inputs SHA `2d8f898f6dfdcabc883c0f17fa25e258a5e13a190ccc81a783cc1f6ee10a85a1` を固定。TUI **341/341通過**（release compile込み57.903秒、試験2.51秒）。T1から新規12件、work内TUI unique341。独立T2R1の取消/残期限2件とrootの優先見出し/入力抑止/再確認を修正し、R2指摘0。rootは残期限・一度のremote cancel/退役・元run入力・global source owner・正常EOF後の保存reply維持を再直読した。実通常binary・二件連続driver・実SSHや正式smokeの受入ではない。

入力抑止が所有交代後も残る不具合について、**production begin_switchのfile_opening解除一行だけ**を外し、対象の実assert失敗を確認（exit101、49.583秒、0pass/1fail）。source bytes/modeをfinallyで完全復元し、全1863 inputsの同一manifest照合を通した。[負対照の生出力](evidence/t2-negative-sticky-opening-v1.log)・[復元監査](evidence/t2-negative-sticky-opening-v1-audit.json)。compile/setupの失敗ではない。

**同じ保存済み修正test binary** SHA `372fd4f4f04d50171f51af30f93c1817e7275b58efa85177e7ad3edec0715fe4` /0755を再使用し、対象1件0.006秒と全341件2.488秒が再通過。前後のbinary SHA/modeも一致した。[対象replay](evidence/t2-fixed-replay-exact-v2.json)・[全体replay](evidence/t2-fixed-replay-all-v2.json)。共有release targetの最新test exeは負対照版に上書きされているので、固定再実行にはこの保存済み正例を使う。通常pairのbuildは復元したsourceから別に行う。

旧policyの実失敗部分：
```text

thread 'interactive::tests::ownership_switch_clears_opening_gate_and_new_input_works' (2560770) panicked at crates/tui/src/interactive.rs:1775:9:
assertion `left == right` failed
  left: None
 right: Some(Keys([110, 101, 119]))
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
test interactive::tests::ownership_switch_clears_opening_gate_and_new_input_works ... FAILED

failures:

failures:
    interactive::tests::ownership_switch_clears_opening_gate_and_new_input_works

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 340 filtered out; finished in 0.00s

error: test failed, to rerun pass `-p sodashitsu-tui --lib`
```
