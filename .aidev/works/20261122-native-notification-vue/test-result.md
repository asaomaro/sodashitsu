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

## リリース再検証 R2

候補 `709cdaf2` で型検査と配布アセットの一致を確認した。Vue単体105件、Rustワイヤ10件、サーバー通知14件、実PTYとの結合1件、実Chromium6件の計136件が成功した。R1で見つかったワークスペース削除後の接続継続、旧購読の期限切れ後の同一WS、保存済み判断の認証済み再接続、対象のworkspace・pane・run・通知IDを確認した。受け入れ判定はAC1–3すべてpass。R2の正対照では失敗は発生していない。

旧候補 `ea01aefe` に同じ期限切れ試験を適用した負対照では、切替後も継続するべき接続が閉じた。試験ファイルだけを外部worktreeへ一時適用し、終了後に元との差分が0件であることを確認した。原ログは `/tmp/soda-native-notification-vue-review-timeout-negative-exact.log`。

```text
    Error: expect(received).toBe(expected) // Object.is equality

    Expected: 0
    Received: 1

      487 |   await page.clock.fastForward(5100);
      488 |   await expect(page.locator('.connection')).toHaveText('接続済み');
    > 489 |   expect(closes).toBe(0);
          |                  ^
      490 |   const obsolete = held as { socket: WebSocketRoute; frame: string } | null;
```

### 起動確認 R2

```text
smoke: 20261122-native-notification-vue
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && /home/asaomaro/.cargo/bin/cargo fmt -- --check
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && ./scripts/smoke --notification-vue
$ vue-tsc --noEmit

 RUN  v5.0.1 /tmp/soda-native-live-external-omw5fkrr/worktree/web


 Test Files  2 passed (2)
      Tests  105 passed (105)
   Start at  11:34:14
   Duration  916ms (tests 50%, transform 43%, import 6%, worker 1%)

$ vue-tsc --noEmit && vite build && node scripts/build-display.mjs
vite v8.3.0 building client environment for production...
transforming...
✓ 122 modules transformed.
rendering chunks...
computing gzip size...
dist/index.html        0.38 kB │ gzip:   0.27 kB
dist/assets/app.css   30.03 kB │ gzip:   6.72 kB
dist/assets/app.js   809.34 kB │ gzip: 229.40 kB

[plugin builtin:vite-reporter]
(!) Some chunks are larger than 500 kB after minification. Consider:
- Using dynamic import() to code-split the application
- Use build.rolldownOptions.output.codeSplitting to improve chunking: https://rolldown.rs/reference/OutputOptions.codeSplitting
- Adjust chunk size limit for this warning via build.chunkSizeWarningLimit.
✓ built in 954ms

running 10 tests
..........
test result: ok. 10 passed; 0 failed; 0 ignored; 0 measured; 103 filtered out; finished in 0.01s


running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 5 filtered out; finished in 0.00s


running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 9 filtered out; finished in 0.00s


running 14 tests
..............
test result: ok. 14 passed; 0 failed; 0 ignored; 0 measured; 1097 filtered out; finished in 0.89s


running 1 test
.
test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 1110 filtered out; finished in 1.44s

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

warning: methods `id`, `owner`, `origin`, `publish`, and `ended` are never used
   --> crates/server/src/runtime/panes/preview.rs:114:31
    |
113 | impl ManagedViewer {
    | ------------------ methods in this implementation
114 |     pub(in crate::runtime) fn id(&self) -> Uuid {
    |                               ^^
...
118 |     pub(in crate::runtime) fn owner(&self) -> &super::ConnectionGrant {
    |                               ^^^^^
...
122 |     pub(in crate::runtime) fn origin(&self) -> &str {
    |                               ^^^^^^
...
126 |     pub(in crate::runtime) fn publish<T>(
    |                               ^^^^^^^
...
139 |     pub(in crate::runtime) async fn ended(&self) {
    |                                     ^^^^^

warning: method `assignment_ended` is never used
   --> crates/server/src/runtime/panes/preview.rs:188:37
    |
157 | impl HelperProof {
    | ---------------- method in this implementation
...
188 |     pub(in crate::runtime) async fn assignment_ended(&self) {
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
  --> crates/server/src/runtime/ws/preview.rs:58:5
   |
54 | pub(super) struct Pending {
   |                   ------- field in this struct
...
58 |     deadline: Instant,
   |     ^^^^^^^^

warning: constant `TOTAL` is never used
  --> crates/server/src/runtime/ws/preview/controller.rs:22:7
   |
22 | const TOTAL: usize = 32;
   |       ^^^^^

warning: constant `PROBES_PER_WS` is never used
  --> crates/server/src/runtime/ws/preview/controller.rs:23:7
   |
23 | const PROBES_PER_WS: usize = 2;
   |       ^^^^^^^^^^^^^

warning: constant `HELPERS_PER_WS` is never used
  --> crates/server/src/runtime/ws/preview/controller.rs:24:7
   |
24 | const HELPERS_PER_WS: usize = 8;
   |       ^^^^^^^^^^^^^^

warning: fields `expires` and `binding` are never read
  --> crates/server/src/runtime/ws/preview/controller.rs:50:5
   |
48 | struct ProbeSlot {
   |        --------- fields in this struct
49 |     task: Task<Locator>,
50 |     expires: Instant,
   |     ^^^^^^^
51 |     binding: Binding,
   |     ^^^^^^^

warning: field `ready` is never read
  --> crates/server/src/runtime/ws/preview/controller.rs:57:5
   |
55 | struct Task<T> {
   |        ---- field in this struct
56 |     live: Arc<RunSendGate>,
57 |     ready: watch::Sender<Option<Result<T>>>,
   |     ^^^^^

warning: associated items `new`, `check`, `publish`, `ready`, `failed`, and `finished` are never used
   --> crates/server/src/runtime/ws/preview/controller.rs:62:8
    |
 61 | impl<T: Clone> Task<T> {
    | ---------------------- associated items in this implementation
 62 |     fn new() -> Self {
    |        ^^^
...
 70 |     fn check(&self) -> Result<()> {
    |        ^^^^^
...
 74 |     fn publish(&self, value: T) -> Result<()> {
    |        ^^^^^^^
...
 80 |     async fn ready(&self) -> Result<T> {
    |              ^^^^^
...
100 |     fn failed(&self, failure: Failure) {
    |        ^^^^^^
...
110 |     fn finished(&self) {
    |        ^^^^^^^^

warning: struct `Ready` is never constructed
   --> crates/server/src/runtime/ws/preview/controller.rs:120:31
    |
120 | pub(in crate::runtime) struct Ready<T> {
    |                               ^^^^^

warning: method `publish` is never used
   --> crates/server/src/runtime/ws/preview/controller.rs:128:31
    |
127 | impl<T> Ready<T> {
    | ---------------- method in this implementation
128 |     pub(in crate::runtime) fn publish<R>(&self, effect: impl FnOnce() -> R) -> Result<R> {
    |                               ^^^^^^^

warning: methods `probe`, `serve_probe`, `start`, `serve_helper`, `stop`, and `owner_left` are never used
   --> crates/server/src/runtime/ws/preview/controller.rs:148:37
    |
142 | impl Controller {
    | --------------- methods in this implementation
...
148 |     pub(in crate::runtime) async fn probe(
    |                                     ^^^^^
...
179 |     async fn serve_probe(
    |              ^^^^^^^^^^^
...
239 |     pub(in crate::runtime) async fn start(
    |                                     ^^^^^
...
280 |     async fn serve_helper(
    |              ^^^^^^^^^^^^
...
331 |     pub(in crate::runtime) async fn stop(&self, owner: Uuid, viewer: Uuid) -> Result<()> {
    |                                     ^^^^
...
357 |     pub(in crate::runtime) fn owner_left(&self, owner: Uuid) {
    |                               ^^^^^^^^^^

warning: methods `reserve_probe` and `reserve_helper` are never used
   --> crates/server/src/runtime/ws/preview/controller.rs:397:8
    |
396 | impl Slots {
    | ---------- methods in this implementation
397 |     fn reserve_probe(&mut self, key: Key, parent: &str) -> Result<(Arc<ProbeSlot>, bool)> {
    |        ^^^^^^^^^^^^^
...
419 |     fn reserve_helper(
    |        ^^^^^^^^^^^^^^

warning: method `consume` is never used
   --> crates/server/src/runtime/ws/preview/controller.rs:453:8
    |
452 | impl ProbeSlot {
    | -------------- method in this implementation
453 |     fn consume(&self, binding: &Binding, proof: &Proof) -> Result<bool> {
    |        ^^^^^^^

warning: function `binding` is never used
   --> crates/server/src/runtime/ws/preview/controller.rs:478:4
    |
478 | fn binding(key: Key, parent: &str) -> Result<Binding> {
    |    ^^^^^^^

warning: function `room` is never used
   --> crates/server/src/runtime/ws/preview/controller.rs:482:4
    |
482 | fn room<T>(entries: &HashMap<Key, Arc<T>>, owner: Uuid, per_owner: usize) -> Result<()> {
    |    ^^^^

warning: function `remove` is never used
   --> crates/server/src/runtime/ws/preview/controller.rs:491:4
    |
491 | fn remove<T>(entries: &mut HashMap<Key, Arc<T>>, key: Key, expected: &Arc<T>) {
    |    ^^^^^^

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

Running 6 tests using 1 worker

(node:1137938) Warning: The 'NO_COLOR' env is ignored due to the 'FORCE_COLOR' env being set.
(Use `node --trace-warnings ...` to show where the warning was created)


[1/6] tests/notifications.spec.ts:110:1 › served Vue shares a durable decision and cannot revive it from an older browser reply
[2/6] tests/notifications.spec.ts:212:1 › served Vue switches notification authority across the real OpenSSH scope
[3/6] tests/notifications.spec.ts:322:1 › served Vue rejects a buffered decision after the same pane starts a replacement run
[4/6] tests/notifications.spec.ts:358:1 › served Vue ignores an old live event when selecting the same workspace again
[5/6] tests/notifications.spec.ts:414:1 › served Vue never replays a held decision into a newly authenticated connection
[6/6] tests/notifications.spec.ts:452:1 › served Vue keeps the same connection after an old notification subscription times out
  6 passed (43.3s)
$ test -z "$(git -C /tmp/soda-native-live-external-omw5fkrr/worktree status --porcelain)"
smoke: pass (exit 0, 3 本)
```

## 回帰試験の負対照 R3

ワークスペースが無ければ常に `NotFound` とする旧判定だけを戻し、同じ管理WSを維持する回帰試験を実行した。試験は管理WSのリセットで失敗した。その後ソースをバイト比較で復元し、同じ試験を再ビルドして成功した。修正時点の配布コードとAC1〜3のリリース検証136件はR2と同じ。

```text
$ CARGO_INCREMENTAL=0 cargo test --locked --offline -p sodashitsu-server --lib notification_live_ws_removes_the_current_notice_without_closing_the_socket
running 1 test
test runtime::panes::hub::topology::tests::reports::notification_ws::notification_live_ws_removes_the_current_notice_without_closing_the_socket ... FAILED

failures:

---- runtime::panes::hub::topology::tests::reports::notification_ws::notification_live_ws_removes_the_current_notice_without_closing_the_socket stdout ----

thread 'runtime::panes::hub::topology::tests::reports::notification_ws::notification_live_ws_removes_the_current_notice_without_closing_the_socket' (1150478) panicked at crates/server/src/runtime/panes/tests/pane_question_ws.rs:60:14:
called `Result::unwrap()` on an `Err` value: Protocol(ResetWithoutClosingHandshake)
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    runtime::panes::hub::topology::tests::reports::notification_ws::notification_live_ws_removes_the_current_notice_without_closing_the_socket

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 1119 filtered out; finished in 0.57s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

復元後の同じ試験

```text
running 1 test
test runtime::panes::hub::topology::tests::reports::notification_ws::notification_live_ws_removes_the_current_notice_without_closing_the_socket ... ok

test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 1119 filtered out; finished in 0.46s

```
