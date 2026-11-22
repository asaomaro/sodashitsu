# テスト結果 · サーバー内のWebプレビューヘルパー管理接続

## 検証条件

`54a6bff80727ea8b2f136603c62d7e49dec12857` を隔離した外部worktreeで固定し、Linuxのrelease、配布 `soda` と `sodactl`、実Chromium、実OpenSSHを起動した。サーバー内の入口は隔離試験プロセスから正規のクライアント資格と現在の表示許可で実行した。リソースの計測は同じ試験プロセスの `/proc` と同じ状態ディレクトリで、別の試験を並走させず採取した。

## 受け入れ基準

- AC1 合格。実ブラウザー役の通常WSで現在の表示先を許可し、内部ヘルパーの準備通知の表示ID、run、Originが一致した。実上流へSSE、アプリWSを結線し、表示を同じ要求で受理した。起動前後で子プロセス、PTY、状態ディレクトリ配下の全パス、既存認証ファイルの内容が一致した。追加TCP待受は実ループバック転送の一件のみ。
- AC2 合格。別管理WS、別ログイン、許可取消、旧runで内部割当てを拒否した。開始期限の等号は受付されず、受理後は別の返信期限まで継続した。実上流の書込みの受信は1件で、同じ返信を期限まで保留した後、新しい期限の再呼出しも拒否した。初回準備通知直前のrun終了、取消返信の保留と停止で旧成功を返さなかった。[負対照](review.md#タスク点検ログ)
- AC3 合格。表示元WSの閉鎖、ログアウト、ペインrunの失効、サーバー停止を別々に行った。実アプリのSSE、WebSocket、元のループバック、専用管理IDと共有runが終了した。個別の元WS閉鎖後は別表示のWSエコー、同じ別PTYの子シェルが変換した入力の表示が続いた。明示停止は正常終了した。待受の終了を試験で保留した間は内部管理IDの枠が残り、停止が新しい登録を拒否し、実listenerの終了後に枠が返った。配布手動CLIの実Chromium・OpenSSHも通過した。

## 実行結果

Rust試験は227実行が成功した。内部接続の10実行と機器WSの3実行は、他のプレビュー対象と重複する。専用のリソース結合1件は単独で実行し、4種類の停止を試した。ChromiumとOpenSSHの手動ヘルパーのシナリオ1件および起動確認4コマンドもすべて成功した。

## 失敗の証跡

最終受け入れラウンドでは失敗が発生しなかった。実装工程の意図した負対照は [独立点検](review.md) に記録した。

## 起動確認

```text
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && /home/asaomaro/.cargo/bin/cargo fmt -- --check
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && ./scripts/smoke --preview-managed-local

running 11 tests
i..........
test result: ok. 10 passed; 0 failed; 1 ignored; 0 measured; 1085 filtered out; finished in 1.48s


running 1 test
.
test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 1095 filtered out; finished in 4.70s


running 4 tests
....
test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s


running 32 tests
................................
test result: ok. 32 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 3.51s


running 4 tests
....
test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.66s


running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s


running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s


running 24 tests
........................
test result: ok. 24 passed; 0 failed; 0 ignored; 0 measured; 81 filtered out; finished in 0.01s


running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 5 filtered out; finished in 0.00s


running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 9 filtered out; finished in 0.00s


running 65 tests
.................................................................
test result: ok. 65 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.13s


running 81 tests
..................ii.............................................................
test result: ok. 79 passed; 0 failed; 2 ignored; 0 measured; 1015 filtered out; finished in 6.47s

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
   --> crates/server/src/runtime/panes/mod.rs:272:5
    |
212 | enum Job {
    |      --- variant in this enum
...
272 |     ManagedPreviewViewer(
    |     ^^^^^^^^^^^^^^^^^^^^

warning: method `managed_preview_viewer` is never used
   --> crates/server/src/runtime/panes/mod.rs:598:25
    |
432 | impl Hub {
    | -------- method in this implementation
...
598 |     pub(super) async fn managed_preview_viewer(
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

warning: methods `owner` and `ended` are never used
   --> crates/server/src/runtime/panes/preview.rs:113:31
    |
112 | impl ManagedViewer {
    | ------------------ methods in this implementation
113 |     pub(in crate::runtime) fn owner(&self) -> &super::ConnectionGrant {
    |                               ^^^^^
...
117 |     pub(in crate::runtime) async fn ended(&self) {
    |                                     ^^^^^

warning: method `assignment_ended` is never used
   --> crates/server/src/runtime/panes/preview.rs:169:37
    |
134 | impl HelperProof {
    | ---------------- method in this implementation
...
169 |     pub(in crate::runtime) async fn assignment_ended(&self) {
    |                                     ^^^^^^^^^^^^^^^^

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

preview gateway smoke: Chromium authorization, POST, SSE, app WS, 23 B sockets revoked with B2 live, physical OpenSSH cut preserves A
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && /home/asaomaro/.cargo/bin/cargo test --release --locked --quiet -p sodashitsu-server --lib runtime::machines::proxy::websocket -- --test-threads=4

running 8 tests
........
test result: ok. 8 passed; 0 failed; 0 ignored; 0 measured; 1088 filtered out; finished in 0.42s

$ test -z "$(git -C /tmp/soda-native-live-external-omw5fkrr/worktree status --porcelain)"
smoke: pass (exit 0, 4 本)
```

## 検証範囲

- 通常のテストでignoreになる隔離資源の結合試験は単独で実行済み。専用のOpenSSH計測用バックエンドは、このworkでは配布の実サーバーと実OpenSSHに置き換えている。
- 内部の起動処理は今回のテストから呼び出した。配布ビルドでは外部の自動起動入口の結線が後続なので、内部の入口などに未使用の警告が出る。ブラウザーPCの証明、操作元から別機器へつなぐ経路、Vueの自動起動を後続で結線する。
- 追加した `--preview-managed-local` は開発用の起動確認。隔離設定で実行した後、通常のaidev設定を復元した。
