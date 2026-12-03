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
