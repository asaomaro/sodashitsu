# テスト結果 · VueでClaude Codeの通知の判断を共有する

## 実行したもの

候補 `ea01aefe` をソース作業ツリーから離れた `/tmp/soda-native-live-external-omw5fkrr/worktree` に固定して実行した。

- Vueの型検査・配布アセットの再生成。再生成後も固定worktreeの差分は0件。
- Vueの通知・クライアント単体104件、Rustの通知ワイヤ10件、サーバー通知13件、実PTYの現行待機入力1件、配布Vueの実Chromium5件。合計133件成功。
- 配布 `soda` と `sodactl` の実プロセスで、実PTY・二つの通常WS・判断の保存・同じ設定での再起動を確認した。

## 受け入れ基準ごとの判定

- AC1 pass。実PTYによる報告と現在待機を、同じ通知ID・runの二画面で照合した。判断により一覧から消え、先送りから元のペインを選べた。後続の同runの待機は別IDで表示された。
- AC2 pass。遅い旧返信のあとも最新判断が維持された。再起動後の実WSは元通知の保存状態を返した。実OpenSSH先の別画面では対応済みの通知IDと返信を照合し、元の画面には元の先送りが残った。
- AC3 pass。runの交代、ワークスペースA→B→A、ログアウトして再認証、他画面の判断のあと、旧watchや旧操作を公開・再送しないことを確認した。

## 失敗の証跡

このリリース検証ラウンドでは失敗が発生していない。実装工程で検出した切替先通知の失敗と原因は `review.md` のT4に記録した。

## 起動確認

```text
smoke: 20261122-native-notification-vue
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && /home/asaomaro/.cargo/bin/cargo fmt -- --check
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && ./scripts/smoke --notification-vue
$ vue-tsc --noEmit

 RUN  v5.0.1 /tmp/soda-native-live-external-omw5fkrr/worktree/web


 Test Files  2 passed (2)
      Tests  104 passed (104)
   Start at  11:11:17
   Duration  965ms (tests 49%, transform 44%, import 6%, worker 1%)

$ vue-tsc --noEmit && vite build && node scripts/build-display.mjs
vite v8.3.0 building client environment for production...
transforming...
✓ 122 modules transformed.
rendering chunks...
computing gzip size...
dist/index.html        0.38 kB │ gzip:   0.27 kB
dist/assets/app.css   30.03 kB │ gzip:   6.72 kB
dist/assets/app.js   808.91 kB │ gzip: 229.29 kB

[plugin builtin:vite-reporter]
(!) Some chunks are larger than 500 kB after minification. Consider:
- Using dynamic import() to code-split the application
- Use build.rolldownOptions.output.codeSplitting to improve chunking: https://rolldown.rs/reference/OutputOptions.codeSplitting
- Adjust chunk size limit for this warning via build.chunkSizeWarningLimit.
✓ built in 962ms

running 10 tests
..........
test result: ok. 10 passed; 0 failed; 0 ignored; 0 measured; 103 filtered out; finished in 0.01s


running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 5 filtered out; finished in 0.00s


running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 9 filtered out; finished in 0.00s


running 13 tests
.............
test result: ok. 13 passed; 0 failed; 0 ignored; 0 measured; 1091 filtered out; finished in 0.81s


running 1 test
.
test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 1103 filtered out; finished in 1.45s

warning: method `close_preview_lease` is never used
   --> crates/server/src/runtime/lifecycle.rs:310:19
    |
305 | impl ConnectionGrant {
    | -------------------- method in this implementation
...
310 |     pub(super) fn close_preview_lease(&self) {
    |                   ^^^^^^^^^^^^^^^^^^^
    |
    = note: `#[warn(dead_code)]` (part of `#[warn(unused)]`) on by default

warning: variant `ManagedPreviewViewer` is never constructed
   --> crates/server/src/runtime/panes/mod.rs:276:5
    |
214 | enum Job {
    |      --- variant in this enum
...
276 |     ManagedPreviewViewer(
    |     ^^^^^^^^^^^^^^^^^^^^

warning: method `managed_preview_viewer` is never used
   --> crates/server/src/runtime/panes/mod.rs:608:25
    |
438 | impl Hub {
    | -------- method in this implementation
...
608 |     pub(super) async fn managed_preview_viewer(
    |                         ^^^^^^^^^^^^^^^^^^^^^^

warning: field `scope` is never read
   --> crates/server/src/runtime/panes/preview.rs:109:5
    |
104 | pub(in crate::runtime) struct ManagedViewer {
    |                               ------------- field in this struct
...
109 |     scope: Arc<super::BindingScope>,
    |     ^^^^^
    |
    = note: `ManagedViewer` has a derived impl for the trait `Clone`, but this is intentionally ignored during dead code analysis

warning: methods `owner`, `origin`, `publish`, and `ended` are never used
   --> crates/server/src/runtime/panes/preview.rs:114:31
    |
113 | impl ManagedViewer {
    | ------------------ methods in this implementation
114 |     pub(in crate::runtime) fn owner(&self) -> &super::ConnectionGrant {
    |                               ^^^^^
...
118 |     pub(in crate::runtime) fn origin(&self) -> &str {
    |                               ^^^^^^
...
122 |     pub(in crate::runtime) fn publish<T>(
    |                               ^^^^^^^
...
135 |     pub(in crate::runtime) async fn ended(&self) {
    |                                     ^^^^^

warning: method `assignment_ended` is never used
   --> crates/server/src/runtime/panes/preview.rs:184:37
    |
153 | impl HelperProof {
    | ---------------- method in this implementation
...
184 |     pub(in crate::runtime) async fn assignment_ended(&self) {
    |                                     ^^^^^^^^^^^^^^^^

warning: method `ended` is never used
  --> crates/server/src/runtime/panes/preview/viewers.rs:90:25
   |
54 | impl Assignment {
   | --------------- method in this implementation
...
90 |     pub(super) async fn ended(&self) {
   |                         ^^^^^

warning: field `deadline` is never read
  --> crates/server/src/runtime/ws/preview.rs:57:5
   |
53 | pub(super) struct Pending {
   |                   ------- field in this struct
...
57 |     deadline: Instant,
   |     ^^^^^^^^

warning: struct `LocalRpc` is never constructed
  --> crates/server/src/runtime/ws/preview/local.rs:22:31
   |
22 | pub(in crate::runtime) struct LocalRpc {
   |                               ^^^^^^^^

warning: associated items `new`, `with_ready_proof`, and `connection` are never used
  --> crates/server/src/runtime/ws/preview/local.rs:34:31
   |
33 | impl LocalRpc {
   | ------------- associated items in this implementation
34 |     pub(in crate::runtime) fn new(
   |                               ^^^
...
60 |     pub(super) fn with_ready_proof(
   |                   ^^^^^^^^^^^^^^^^
...
68 |     pub(super) fn connection(&self) -> &ConnectionGrant {
   |                   ^^^^^^^^^^

warning: struct `InFlight` is never constructed
  --> crates/server/src/runtime/ws/preview/local.rs:79:8
   |
79 | struct InFlight<'a> {
   |        ^^^^^^^^

warning: function `receive` is never used
   --> crates/server/src/runtime/ws/preview/local.rs:173:10
    |
173 | async fn receive(
    |          ^^^^^^^

warning: function `rejected` is never used
   --> crates/server/src/runtime/ws/preview/local.rs:270:4
    |
270 | fn rejected(failure: Failure) -> CallError {
    |    ^^^^^^^^

warning: struct `ManagedRun` is never constructed
  --> crates/server/src/runtime/ws/preview/managed.rs:19:31
   |
19 | pub(in crate::runtime) struct ManagedRun {
   |                               ^^^^^^^^^^

warning: methods `ready`, `request_stop`, and `wait` are never used
  --> crates/server/src/runtime/ws/preview/managed.rs:30:37
   |
29 | impl ManagedRun {
   | --------------- methods in this implementation
30 |     pub(in crate::runtime) async fn ready(&mut self) -> Result<Attached, io::Error> {
   |                                     ^^^^^
...
40 |     pub(in crate::runtime) fn request_stop(&mut self) {
   |                               ^^^^^^^^^^^^
...
48 |     pub(in crate::runtime) async fn wait(&mut self) -> Result<(), Error> {
   |                                     ^^^^

warning: function `start` is never used
  --> crates/server/src/runtime/ws/preview/managed.rs:77:33
   |
77 | pub(in crate::runtime) async fn start(
   |                                 ^^^^^

warning: function `assignment_ended` is never used
   --> crates/server/src/runtime/ws/preview/managed.rs:177:10
    |
177 | async fn assignment_ended(mut assignment: watch::Receiver<Option<PreviewHelperProof>>) {
    |          ^^^^^^^^^^^^^^^^

ok notifications: real PTY reports, two WS sessions, durable decisions, fresh run after restart

Running 5 tests using 1 worker

(node:1078020) Warning: The 'NO_COLOR' env is ignored due to the 'FORCE_COLOR' env being set.
(Use `node --trace-warnings ...` to show where the warning was created)


[1/5] tests/notifications.spec.ts:92:1 › served Vue shares a durable decision and cannot revive it from an older browser reply
[2/5] tests/notifications.spec.ts:175:1 › served Vue switches notification authority across the real OpenSSH scope
[3/5] tests/notifications.spec.ts:285:1 › served Vue rejects a buffered decision after the same pane starts a replacement run
[4/5] tests/notifications.spec.ts:321:1 › served Vue ignores an old live event when selecting the same workspace again
[5/5] tests/notifications.spec.ts:377:1 › served Vue never replays a held decision into a newly authenticated connection
  5 passed (40.5s)
$ test -z "$(git -C /tmp/soda-native-live-external-omw5fkrr/worktree status --porcelain)"
smoke: pass (exit 0, 3 本)
```

## 未検証の穴

- この作業の実行対象はLinuxの配布VueとChromium。macOS・Windows、TUI・ネイティブ通知ウィンドウ、OS通知と同種の配送処理、会話要約は親計画の残りに記録する。
