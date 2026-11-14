# テスト結果: process transport

## 実行したもの

- cargo fmt --all -- --check: pass。
- cargo clippy --workspace --all-features --all-targets -- -D warnings: pass。
- cargo test --workspace --all-features --locked: 29 passed / 0 failed / 0 skipped（unit6、process integration13、既存codec/CLI10）。
- cargo build --release --locked: pass（既定feature）。
- cargo build --release --locked -p sodashitsu-extension-host --features test-support --bin soda-extension-fixture --example process_smoke: pass。
- Rust1.100.0、WSL2 Linux x86_64。

## 受け入れ基準ごとの判定

- AC1: pass — 実native/Nodeのecho/Unicode/分割/invalid/EOF、stderr分離を確認。
- AC2: pass — 512行/8MiB/inflight、stdout/stderr未消費、held packet/receiver閉鎖でbounded/cancelを確認。
- AC3: pass — 明示stop/自然exit/handle drop/runtime shutdown、SIGTERM無視の子孫を確認。
- AC4: pass — spawn/pipe/stall/期限helper、終了後send拒否、再stop/wait、正常stdio先行閉鎖とEOF drainを確認。
- AC5: pass — 外部worktreeのrelease smokeでframe/line/processを起動。
- AC6: pass — checks/docsと重要taskcheck/crossを実施。最終独立reviewは次工程で記録。

## 失敗の証跡

修正前で実行したnegative controlの原出力。修正後passとbytes復元も確認した。

### negative-control.txt

```text
$ cargo test -p sodashitsu-extension-host --all-features cleanup_handles_one_reader -- --nocapture

running 1 test
test process::io::tests::cleanup_handles_one_reader_finishing_before_the_other ... FAILED

failures:

failures:
    process::io::tests::cleanup_handles_one_reader_finishing_before_the_other

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 3 filtered out; finished in 0.00s

   Compiling sodashitsu-extension-host v0.1.0 (/workspaces/sodashiitsu-rust/crates/extension-host)
warning: associated function `new` is never used
   --> crates/extension-host/src/process/mod.rs:123:8
    |
122 | impl Budget {
    | ----------- associated function in this implementation
123 |     fn new(max: usize) -> Self {
    |        ^^^
    |
    = note: `#[warn(dead_code)]` (part of `#[warn(unused)]`) on by default

warning: associated function `new` is never used
   --> crates/extension-host/src/process/mod.rs:141:8
    |
140 | impl Budgets {
    | ------------ associated function in this implementation
141 |     fn new() -> Self {
    |        ^^^

warning: field `data` is never read
   --> crates/extension-host/src/process/mod.rs:151:5
    |
150 | struct PendingLine {
    |        ----------- field in this struct
151 |     data: Vec<u8>,
    |     ^^^^

warning: struct `Wiring` is never constructed
   --> crates/extension-host/src/process/mod.rs:268:8
    |
268 | struct Wiring {
    |        ^^^^^^

warning: function `channels` is never used
   --> crates/extension-host/src/process/mod.rs:278:4
    |
278 | fn channels(id: u32) -> (Process, Wiring) {
    |    ^^^^^^^^

warning: constant `WRITE_STALL` is never used
 --> crates/extension-host/src/process/io.rs:8:18
  |
8 | pub(super) const WRITE_STALL: Duration = Duration::from_secs(30);
  |                  ^^^^^^^^^^^

warning: function `cancelled` is never used
 --> crates/extension-host/src/process/io.rs:9:21
  |
9 | pub(super) async fn cancelled(rx: &mut watch::Receiver<bool>) {
  |                     ^^^^^^^^^

warning: function `fault` is never used
  --> crates/extension-host/src/process/io.rs:19:4
   |
19 | fn fault(tx: &mpsc::Sender<Cause>, cause: Cause) {
   |    ^^^^^

warning: function `writer` is never used
  --> crates/extension-host/src/process/io.rs:23:21
   |
23 | pub(super) async fn writer<W: AsyncWrite + Unpin>(
   |                     ^^^^^^

warning: function `stdout` is never used
  --> crates/extension-host/src/process/io.rs:55:21
   |
55 | pub(super) async fn stdout<R: AsyncRead + Unpin>(
   |                     ^^^^^^

warning: function `stderr` is never used
  --> crates/extension-host/src/process/io.rs:93:21
   |
93 | pub(super) async fn stderr<R: AsyncRead + Unpin>(
   |                     ^^^^^^

warning: struct `IoTasks` is never constructed
   --> crates/extension-host/src/process/io.rs:116:19
    |
116 | pub(super) struct IoTasks {
    |                   ^^^^^^^

warning: method `finish` is never used
   --> crates/extension-host/src/process/io.rs:122:18
    |
121 | impl IoTasks {
    | ------------ method in this implementation
122 |     pub async fn finish(&mut self, deadline: Instant) -> bool {
    |                  ^^^^^^

warning: multiple fields are never read
   --> crates/extension-host/src/process/mod.rs:270:5
    |
268 | struct Wiring {
    |        ------ fields in this struct
269 |     input: mpsc::Receiver<PendingLine>,
270 |     stop: mpsc::Receiver<()>,
    |     ^^^^
271 |     eof: watch::Receiver<bool>,
    |     ^^^
272 |     exit: watch::Sender<Option<ExitReport>>,
    |     ^^^^
273 |     closed: Arc<AtomicBool>,
    |     ^^^^^^
274 |     budgets: Budgets,
    |     ^^^^^^^
275 |     stdout: mpsc::Sender<OutputPacket>,
    |     ^^^^^^
276 |     stderr: mpsc::Sender<StderrPacket>,
    |     ^^^^^^
    |
    = note: `#[warn(dead_code)]` (part of `#[warn(unused)]`) on by default

warning: `sodashitsu-extension-host` (lib) generated 13 warnings
warning: `sodashitsu-extension-host` (lib test) generated 3 warnings (2 duplicates)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.52s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-extension-host/a2eced8c691f548a/out/sodashitsu_extension_host-a2eced8c691f548a)

thread 'process::io::tests::cleanup_handles_one_reader_finishing_before_the_other' (596985) panicked at /home/asaomaro/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f/tokio-1.54.1/src/runtime/task/core.rs:427:22:
JoinHandle polled after completion
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
error: test failed, to rerun pass `-p sodashitsu-extension-host --lib`
```

### negative-stdio-close.txt

```text
$ cargo test -p sodashitsu-extension-host --all-features normal_stdio_close -- --nocapture

running 1 test
test process::linux::tests::normal_stdio_close_waits_for_the_leader ... FAILED

failures:

failures:
    process::linux::tests::normal_stdio_close_waits_for_the_leader

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 5 filtered out; finished in 2.00s

   Compiling sodashitsu-extension-host v0.1.0 (/workspaces/sodashiitsu-rust/crates/extension-host)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 1.32s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-extension-host/a2eced8c691f548a/out/sodashitsu_extension_host-a2eced8c691f548a)

thread 'process::linux::tests::normal_stdio_close_waits_for_the_leader' (608578) panicked at crates/extension-host/src/process/linux.rs:230:9:
assertion `left == right` failed
  left: OutputIo
 right: Exited
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
error: test failed, to rerun pass `-p sodashitsu-extension-host --lib`
```

### negative-receiver-close.txt

```text
$ cargo test -p sodashitsu-extension-host --all-features --test process dropping_a_receiver -- --nocapture

running 1 test
test dropping_a_receiver_cancels_even_an_idle_child ... FAILED

failures:

failures:
    dropping_a_receiver_cancels_even_an_idle_child

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 11 filtered out; finished in 4.00s

   Compiling sodashitsu-extension-host v0.1.0 (/workspaces/sodashiitsu-rust/crates/extension-host)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.60s
     Running tests/process.rs (target/debug/build/sodashitsu-extension-host/f1b7d0de82415f48/out/process-f1b7d0de82415f48)

thread 'dropping_a_receiver_cancels_even_an_idle_child' (620800) panicked at crates/extension-host/tests/process.rs:73:53:
called `Result::unwrap()` on an `Err` value: Elapsed(())
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
error: test failed, to rerun pass `-p sodashitsu-extension-host --test process`
```

### coding中のlint

```text
$ cargo clippy --workspace --all-features --all-targets -- -D warnings
error: spawned process is never `wait()`ed on
  --> crates/extension-host/src/bin/fixture.rs:80:26
   |
80 |               let _child = Command::new(std::env::current_exe().unwrap())
   |  __________________________^
81 | |                 .arg("grandchild")
82 | |                 .spawn()
83 | |                 .unwrap();
   | |_________________________^
```

対応: descendant fixtureはchild.waitで待ち、orphan fixtureだけ意図したexit7を先に行う。通常コードでlint抑止しない。

### negative-held-packets.txt

```text
$ cargo test -p sodashitsu-extension-host --all-features --test process held_packets_do_not_hide -- --nocapture

running 1 test
test held_packets_do_not_hide_receiver_closure_from_permit_waiters ... FAILED

failures:

failures:
    held_packets_do_not_hide_receiver_closure_from_permit_waiters

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 12 filtered out; finished in 4.12s

   Compiling sodashitsu-extension-host v0.1.0 (/workspaces/sodashiitsu-rust/crates/extension-host)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.57s
     Running tests/process.rs (target/debug/build/sodashitsu-extension-host/f1b7d0de82415f48/out/process-f1b7d0de82415f48)

thread 'held_packets_do_not_hide_receiver_closure_from_permit_waiters' (636105) panicked at crates/extension-host/tests/process.rs:73:53:
called `Result::unwrap()` on an `Err` value: Elapsed(())
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
error: test failed, to rerun pass `-p sodashitsu-extension-host --test process`
```

## 起動確認（smoke）

staged patchを作業フォルダ外detached worktreeへ適用して実行した。主workのCLIがmetricsを記録するよう、一時的にsmokeCommandsへ隔離先cdを加えて実行後復元。
新入口は3本目のprocess smoke。原出力/patch hashはsmoke-output.txt、smoke-environment.json。

```text
smoke: 20261114-extension-process-transport
$ cd /tmp/soda-process-smoke-worktree-f7vnucpe/worktree && ./scripts/smoke
smoke: release CLI file/hex, raw bytes, UTF-8/BOM and error contracts passed (9 invocations)
$ cd /tmp/soda-process-smoke-worktree-f7vnucpe/worktree && ./scripts/smoke --lines
smoke: release line CLI, UTF-8/BOM, partial EOF and 4 MiB bounds passed (9 invocations)
$ cd /tmp/soda-process-smoke-worktree-f7vnucpe/worktree && ./scripts/smoke --process
process smoke: 2 explicit runtimes, UTF-8, stderr and EOF cleanup passed
smoke: pass (exit 0, 3 本)
```

## 未検証の穴（skip / 環境不足）

- Windows/macOS backendは未実装、Linux muslの実機は未検証。自動テストのskipは0。
- 承認/scope/環境フィルタ/Node resolver/JSON routing/rate/coalesce/restartはcontrollerの後続。
- server/TUI/desktopは未移行。formal性能予算/起動停止latency比較は未実施。
- groupを意図的に離れた子孫の封じ込め、OS sandbox、runtime終了後の完全reapは保証しない。
- 孤立zombieの最終reapはinitの責任で、group消滅とは表示しない。
- 実利用環境/計画停止は未適用、人間の最終レビューは未実施。
