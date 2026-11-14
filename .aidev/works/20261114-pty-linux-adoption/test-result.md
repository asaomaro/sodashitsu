# テスト結果: Linux PTY採用

## 実行したもの
T1はtest-only6/allfeatures・3default。T2 activationは修正後18allfeatures/4default、clippy alltargets -D warnings成功。実PTYのnormal exit/raw ff00/pause/resume/input full/取消残量/Drop/EOF後leader継続、所有失効とdrain期限、Interruptedの実read/write retry、OwnedChild Dropのkill-before-reaperを検証。T3の実PTY6casesと新release --pty smoke、clippyも成功。workspace fmt/clippy/allfeatures tests/default check/allfeatures release alltargets成功。272passed/0failed/0ignored、51suites（compile-fail docs2含む）に加えてdefault-only unsupported1件、unique273tests。default package4件中model3件は重複計上しない。rootのfrozen/registry archive checksum/依存lock/unsafe auditをt4-source-auditへ記録。外部14smoke/最終独立reviewも成功。

## 受け入れ基準ごとの判定
- AC1: pass — 実TTY/session/foreground/cwd/argv/env/geometry、非UTF8 raw roundtrip、FD継承とsignal/mask resetを検査。
- AC2: pass — unit/実子のqueue上限、partial/EAGAIN/Interrupted、cancel drop counters、paused bulk逆圧と262144bytes再開後完全一致、nonreading input/stopを確認。
- AC3: pass — pixel/WINCH/invalid不変、normal/signal/TERM無視group、EOFとleader寿命、成功/失敗反復全FD不変、所有失効とIO期限を検証。leader_reapedは直接子、grandchild zombieは新親の回収対象と明示。
- AC4: pass — rootの原典/registry published archive checksum/lock/license/MSRV/unsafe監査、Linuxのみ/未対応能力とfinite/live制約を文書化。
- AC5: pass — taskcheck T1 R1指摘0/T2 R1 should2修正R2指摘0、全体検証成功。cross R1指摘0/外部14smoke成功、fresh最終review R1指摘0、task単位local commitと最終着地を記録。親T3は未完了。

## 失敗の証跡
researchのasync probe初回compile error（buffer reborrow/Option PID）、T2 std Childへの変更途中のPid API compile error、clippyのif統合指摘を保持。T2独立点検の2should（EINTR再試行/所有失効時IO期限）を修正し、変更箇所のみを外す負対照で狙ったruntime失敗→exact bytes/hash復旧→positiveを確認。初期版と最終timeout式の両rawを保持し、最後のsourceをexact復旧した。

### async-probe.txt

```text
    Updating crates.io index
     Locking 12 packages to highest Rust 1.100.0 compatible versions
      Adding bytes v1.12.1
      Adding mio v1.2.5
      Adding pin-project-lite v0.2.17
      Adding proc-macro2 v1.0.107
      Adding quote v1.0.47
      Adding signal-hook-registry v1.4.8
      Adding socket2 v0.6.5
      Adding syn v3.0.10
      Adding tokio v1.54.1
      Adding tokio-macros v2.7.2
      Adding unicode-ident v1.0.27
      Adding wasi v0.11.1+wasi-snapshot-preview1
   Compiling libc v0.2.191
   Compiling proc-macro2 v1.0.107
   Compiling quote v1.0.47
   Compiling unicode-ident v1.0.27
   Compiling bytes v1.12.1
   Compiling pin-project-lite v0.2.17
   Compiling syn v3.0.10
   Compiling errno v0.3.15
   Compiling mio v1.2.5
   Compiling socket2 v0.6.5
   Compiling signal-hook-registry v1.4.8
   Compiling tokio-macros v2.7.2
   Compiling tokio v1.54.1
   Compiling soda-pty-adoption-probe v0.0.0 (/workspaces/sodashiitsu-rust/.aidev/tmp/pty-research/probe)
error[E0382]: use of moved value: `b`
  --> src/bin/async.rs:34:69
   |
33 | async fn read_ready(fd:&tokio::io::unix::AsyncFd<std::os::fd::OwnedFd>, b:&mut [u8])->io::Result<usize>{
   |                                                                         - move occurs because `b` has type `&mut [u8]`, which does not implement the `Copy` trait
34 |  loop {let mut ready=fd.readable().await?;if let Ok(r)=ready.try_io(|h|rustix::io::read(h.get_ref(),b).map_err(io::Error::from)){ret...
   |  ----                                                               ^^^                             - use occurs due to use in closure
   |  |                                                                  |
   |  inside of this loop                                                value moved into closure here, in previous iteration of loop
   |
help: consider creating a fresh reborrow of `b` here
   |
34 |  loop {let mut ready=fd.readable().await?;if let Ok(r)=ready.try_io(|h|rustix::io::read(h.get_ref(),&mut *b).map_err(io::Error::from)){return r}}
   |                                                                                                     ++++++

warning: use of deprecated associated function `tokio::io::unix::AsyncFd::<T>::new`: unsound due to lack of I/O safety; use `AsyncFd::register` instead (see https://github.com/tokio-rs/tokio/pull/8587)
  --> src/bin/async.rs:20:43
   |
20 |  let controller=tokio::io::unix::AsyncFd::new(p.controller)?;
   |                                           ^^^
   |
   = note: `#[warn(deprecated)]` on by default

error[E0605]: non-primitive cast: `Option<u32>` as `i32`
  --> src/bin/async.rs:21:108
   |
21 |  let mut cmd=tokio::process::Command::from(cmd);let mut child=cmd.spawn()?;drop(cmd);let pid=Pid::from_raw(child.id() as i32).unwrap();
   |                                                                                                            ^^^^^^^^^^^^^^^^^ an `as` expression can be used to convert enum types to numeric types only if the enum type is unit-only or field-less
   |
   = note: see https://doc.rust-lang.org/reference/items/enumerations.html#casting for more information

Some errors have detailed explanations: E0382, E0605.
For more information about an error, try `rustc --explain E0382`.
warning: `soda-pty-adoption-probe` (bin "async") generated 1 warning
error: could not compile `soda-pty-adoption-probe` (bin "async") due to 2 previous errors; 1 warning emitted
```

### t2-tests-r5.txt

```text
   Compiling sodashitsu-pty v0.1.0 (/workspaces/sodashiitsu-rust/crates/pty)
error[E0599]: no method named `as_raw` found for struct `rustix::process::Pid` in the current scope
  --> crates/pty/src/linux/mod.rs:53:35
   |
53 |         let pid = owned.group.pid.as_raw() as u32;
   |                                   ^^^^^^ this is an associated function, not a method
   |
   = note: found the following associated functions; to be used as methods, functions must have a `self` parameter
   = note: the candidate is defined in an impl for the type `rustix::process::Pid`
help: use associated function syntax instead
   |
53 -         let pid = owned.group.pid.as_raw() as u32;
53 +         let pid = rustix::process::Pid::as_raw() as u32;
   |
help: there is a method `as_raw_pid` with a similar name
   |
53 |         let pid = owned.group.pid.as_raw_pid() as u32;
   |                                         ++++

For more information about this error, try `rustc --explain E0599`.
error: could not compile `sodashitsu-pty` (lib) due to 1 previous error
warning: build failed, waiting for other jobs to finish...
error: could not compile `sodashitsu-pty` (lib test) due to 1 previous error
```

### t2-clippy-r3.txt

```text
    Checking sodashitsu-pty v0.1.0 (/workspaces/sodashiitsu-rust/crates/pty)
error: this `if` statement can be collapsed
   --> crates/pty/src/linux/owned.rs:171:9
    |
171 | /         if !self.group.ownership_lost() {
172 | |             if let (Some(mut child), Some(mut signals)) =
173 | |                 (self.child.take(), self.notifications.take())
...   |
191 | |         }
    | |_________^
    |
    = help: for further information visit https://rust-lang.github.io/rust-clippy/rust-1.100.0/index.html#collapsible_if
    = note: `-D clippy::collapsible-if` implied by `-D warnings`
    = help: to override `-D warnings` add `#[allow(clippy::collapsible_if)]`
help: collapse nested if block
    |
171 ~         if !self.group.ownership_lost()
172 ~             && let (Some(mut child), Some(mut signals)) =
173 |                 (self.child.take(), self.notifications.take())
...
189 |                 }
190 ~             }
    |

error: could not compile `sodashitsu-pty` (lib) due to 1 previous error
warning: build failed, waiting for other jobs to finish...
error: could not compile `sodashitsu-pty` (lib test) due to 1 previous error
```

### negative-eintr-read.txt

```text
   Compiling sodashitsu-pty v0.1.0 (/workspaces/sodashiitsu-rust/crates/pty)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.67s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-pty/de4c9e6322be6de1/out/sodashitsu_pty-de4c9e6322be6de1)

running 1 test
test linux::io::tests::interrupted_ready_io_retries_before_real_raw_reads_and_writes ... FAILED

failures:

---- linux::io::tests::interrupted_ready_io_retries_before_real_raw_reads_and_writes stdout ----

thread 'linux::io::tests::interrupted_ready_io_retries_before_real_raw_reads_and_writes' (3689231) panicked at crates/pty/src/linux/io.rs:240:10:
called `Result::unwrap()` on an `Err` value: Kind(Interrupted)
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    linux::io::tests::interrupted_ready_io_retries_before_real_raw_reads_and_writes

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 17 filtered out; finished in 0.01s

error: test failed, to rerun pass `-p sodashitsu-pty --lib`
```

### negative-eintr-write.txt

```text
   Compiling sodashitsu-pty v0.1.0 (/workspaces/sodashiitsu-rust/crates/pty)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.61s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-pty/de4c9e6322be6de1/out/sodashitsu_pty-de4c9e6322be6de1)

running 1 test
test linux::io::tests::interrupted_ready_io_retries_before_real_raw_reads_and_writes ... FAILED

failures:

---- linux::io::tests::interrupted_ready_io_retries_before_real_raw_reads_and_writes stdout ----

thread 'linux::io::tests::interrupted_ready_io_retries_before_real_raw_reads_and_writes' (3689785) panicked at crates/pty/src/linux/io.rs:256:10:
called `Result::unwrap()` on an `Err` value: Kind(Interrupted)
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    linux::io::tests::interrupted_ready_io_retries_before_real_raw_reads_and_writes

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 17 filtered out; finished in 0.01s

error: test failed, to rerun pass `-p sodashitsu-pty --lib`
```

### negative-ownership-drain-timeout.txt

```text
   Compiling sodashitsu-pty v0.1.0 (/workspaces/sodashiitsu-rust/crates/pty)
warning: field `timed_out` is never read
   --> crates/pty/src/linux/io.rs:185:9
    |
183 | pub(super) struct IoFinish {
    |                   -------- field in this struct
184 |     pub drained: bool,
185 |     pub timed_out: bool,
    |         ^^^^^^^^^
    |
    = note: `#[warn(dead_code)]` (part of `#[warn(unused)]`) on by default

warning: `sodashitsu-pty` (lib test) generated 1 warning
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.57s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-pty/de4c9e6322be6de1/out/sodashitsu_pty-de4c9e6322be6de1)

running 1 test
test linux::tests::ownership_loss_does_not_hide_an_output_drain_timeout ... FAILED

failures:

---- linux::tests::ownership_loss_does_not_hide_an_output_drain_timeout stdout ----

thread 'linux::tests::ownership_loss_does_not_hide_an_output_drain_timeout' (3690318) panicked at crates/pty/src/linux/mod.rs:242:9:
IO deadline expiry must be retained: ExitReport { cause: OwnershipLost, code: None, signal: None, leader_reaped: false, io_drained: false, group_signal_error: true, timed_out: false }
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    linux::tests::ownership_loss_does_not_hide_an_output_drain_timeout

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 17 filtered out; finished in 0.10s

error: test failed, to rerun pass `-p sodashitsu-pty --lib`
```

### negative-ownership-drain-timeout-final.txt

```text
   Compiling sodashitsu-pty v0.1.0 (/workspaces/sodashiitsu-rust/crates/pty)
warning: field `timed_out` is never read
   --> crates/pty/src/linux/io.rs:185:9
    |
183 | pub(super) struct IoFinish {
    |                   -------- field in this struct
184 |     pub drained: bool,
185 |     pub timed_out: bool,
    |         ^^^^^^^^^
    |
    = note: `#[warn(dead_code)]` (part of `#[warn(unused)]`) on by default

warning: `sodashitsu-pty` (lib test) generated 1 warning
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.61s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-pty/de4c9e6322be6de1/out/sodashitsu_pty-de4c9e6322be6de1)

running 1 test
test linux::tests::ownership_loss_does_not_hide_an_output_drain_timeout ... FAILED

failures:

---- linux::tests::ownership_loss_does_not_hide_an_output_drain_timeout stdout ----

thread 'linux::tests::ownership_loss_does_not_hide_an_output_drain_timeout' (3694775) panicked at crates/pty/src/linux/mod.rs:242:9:
IO deadline expiry must be retained: ExitReport { cause: OwnershipLost, code: None, signal: None, leader_reaped: false, io_drained: false, group_signal_error: true, timed_out: false }
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    linux::tests::ownership_loss_does_not_hide_an_output_drain_timeout

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 17 filtered out; finished in 0.10s

error: test failed, to rerun pass `-p sodashitsu-pty --lib`
```

### t3-tests.txt（新example宣言に実file追加前のmanifest check）

```text
error: crates/pty/Cargo.toml: can't find `pty_smoke` example at `examples/pty_smoke.rs` or `examples/pty_smoke/main.rs`. Please specify example.path if you want to use a non-default path.
error: could not parse `sodashitsu-pty` (manifest) due to 1 previous error
```

### t3-fmt-initial.txt（新exampleの括弧誤り）

```text
error: unexpected closing delimiter: `}`
  --> /workspaces/sodashiitsu-rust/crates/pty/examples/pty_smoke.rs:84:1
   |
56 |         if fd.parse::<u32>()?>2 { assert!(!target.as_str().unwrap().starts_with("/dev/pts"))); }
   |                                 - the nearest open delimiter                                - missing open `(` for this delimiter
...
84 | }
   | ^ unexpected closing delimiter

```

## 起動確認（smoke）
committed HEAD 347f14f、外部detached worktree /tmp/soda-pty-external-a3enaf_1/worktreeで14entrypoints成功。新--ptyをsmokeCommandsへ追加し、release実子と全FD反復も外部で起動した。root設定のexact bytes復元はexternal-smoke-env.json。

```text
smoke: 20261114-pty-linux-adoption
$ cd /tmp/soda-pty-external-a3enaf_1/worktree && ./scripts/smoke
smoke: release CLI file/hex, raw bytes, UTF-8/BOM and error contracts passed (9 invocations)
$ cd /tmp/soda-pty-external-a3enaf_1/worktree && ./scripts/smoke --lines
smoke: release line CLI, UTF-8/BOM, partial EOF and 4 MiB bounds passed (9 invocations)
$ cd /tmp/soda-pty-external-a3enaf_1/worktree && ./scripts/smoke --process
process smoke: 2 explicit runtimes, UTF-8, stderr and EOF cleanup passed
$ cd /tmp/soda-pty-external-a3enaf_1/worktree && ./scripts/smoke --launch
launch smoke: native, Node PATH resolution and legacy shell; environment, argv, NDJSON and EOF passed
launch smoke: native, Node PATH resolution and legacy shell; environment, argv, NDJSON and EOF passed
explicit custom runtime executed: True
$ cd /tmp/soda-pty-external-a3enaf_1/worktree && ./scripts/smoke --flow
flow smoke: 2 explicit runtimes, bounded queue, 600 notifications, dropped counts and EOF passed
$ cd /tmp/soda-pty-external-a3enaf_1/worktree && ./scripts/smoke --contracts
contracts: structure/manifest links/synthetic inputs passed (578 rows, 1140 cases)
performance protocol/corpus: regeneration matches
$ cd /tmp/soda-pty-external-a3enaf_1/worktree && ./scripts/smoke --requests
request smoke: 2 explicit runtimes, UTF8/length/JSON/UTF16/reset/sticky-stop and cleanup passed
$ cd /tmp/soda-pty-external-a3enaf_1/worktree && ./scripts/smoke --input
input smoke: 2 explicit runtimes, real line pacing, UTF8/sanitized/tail logs, EOF and stop during rate wait passed
$ cd /tmp/soda-pty-external-a3enaf_1/worktree && ./scripts/smoke --persist
persistence_smoke: read/lock/replace/cancel/pending/cleanup passed
persistence_smoke: release two-process read/modify/write passed
$ cd /tmp/soda-pty-external-a3enaf_1/worktree && ./scripts/smoke --config
config smoke: user/project/root/digest/approve/deny/revoke/disabled/reload/future preservation passed; no extension executed
$ cd /tmp/soda-pty-external-a3enaf_1/worktree && ./scripts/smoke --json-boundary
JSON boundary smoke: 2 explicit runtimes, 90 replies/notifications, budget failure, bad-line reset, LF and cleanup passed
$ cd /tmp/soda-pty-external-a3enaf_1/worktree && ./scripts/smoke --controller
controller smoke: 2 explicit runtimes; hello, panes, features, errors, restart, screen-only disable and shutdown passed
$ cd /tmp/soda-pty-external-a3enaf_1/worktree && ./scripts/smoke --terminal
terminal smoke: 2 width profiles, buffers/history, resize, checkpoint/replay, reset, attributes, reverse wrap, compatible queries/metadata/context notifications, explicit replica reply suppression; finite adoption only
$ cd /tmp/soda-pty-external-a3enaf_1/worktree && ./scripts/smoke --pty
PTY smoke: real Linux TTY/session/group, exact argv boundary, raw ff00, inherited ignored signals/mask reset, WINCH/pixel resize, exit23/0 and all-FD cleanup; no server/live/adoption integration
smoke: pass (exit 0, 14 本)
```

## 未検証の穴（skip / 環境不足）
Windows/macOS/ConPTY/adoption/handoff/broker/server/TUI/terminal stateとのlive結線は対象外。runtimeを先に終了/abortしたときの完全回収は保証せず、callerは停止とExitObserverを待ってからruntimeを終了する。通常同group子孫が対象でsetsid等の逃避をsandboxとして止める保証は無い。
