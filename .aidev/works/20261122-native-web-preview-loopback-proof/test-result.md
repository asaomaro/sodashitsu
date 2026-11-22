# テスト結果 · WebプレビューヘルパーのブラウザーPC確認

## 検証条件

最終候補 `96997c4b` を隔離した外部worktreeへ固定し、Linuxのreleaseビルド、実Chromium、配布の `soda` と `sodactl`、実OpenSSHで検証した。証明の試験は認証済みの呼出し元を表す固定の試験用Bindingで動かした。

## 受け入れ基準

- AC1 合格。公開locatorはID、Origin、同じOriginと固定パスのURLだけ。正しいHostの直下へのGETだけでnonce付きのHTMLを返した。誤Host・重複Host、通常のupstream Host、別パス・クエリ・メソッド・絶対URIでは証明本文が0件だった。IPv6リテラルを親とするBindingは待受作成前に拒否した。実Chromiumが別親のiframeをCSPの `frame-ancestors` で拒否し、該当するメッセージは0件。許可済みの親では実iframeのsource・Origin・IDに一致するメッセージが1件。
- AC2 合格。異なる操作元・経路・物理接続・表示先・親Origin、誤ID・誤secret、再消費を拒否。並行した二つの正しい入力は一つだけ成功した。30秒の直前では消費でき、同じ期限の等号で拒否した。TCPの16枠、17件目、片方を閉じた後の再受付、8192/8193バイト、物理ソケットの5秒直前と等号を確認した。実Chromiumから取得した証明をfixtureの標準入力に渡し、標準出力・標準エラーの両方に現れないことを検査した。
- AC3 合格。明示停止、所有の破棄、期限等号を各々起こし、保留中のTCPとループバック待受が実際に閉じ、接続枠がすべて返った。最初の物理writeの直前、部分writeのあとで止めた実GET応答も失効後の本文を送らなかった。配布CLIの実ChromiumとOpenSSHを使った従来の手動転送も確認した。

## 失敗の証跡

最終releaseの受け入れラウンドでは失敗が発生しなかった。前の候補 `d535683d` はRust228実行と起動確認3コマンドを通ったが、最終レビューが別途、IPv6リテラル親での実Chromiumの拒否を再現した。実装工程で意図的に修正を外した負対照のログは [独立点検](review.md#タスク点検ログ) にある。

## 未検証の穴

- IPv6リテラルで開いた管理Originは証明発行の対象外。証明が必要な場合は設定済みのホスト名で接続する。
- 操作WSへの実結線、ブラウザーへの起動導線と選択されたBへの内部管理経路は後続の作業。ここでのRustの呼出し元は項目別にBindingを差し替え、通常のWSを経由するE2Eは手動CLIの回帰試験を実行した。
- 試験専用のChromium入口はsmokeから単独で実行する。サーバー側の他のignored試験はこの工程の公開入口に変化が無いため実行対象外。新しいsmokeの入口は `scripts/smoke --preview-loopback-proof`。外部worktreeを固定した工程の設定に追加して実行した。

## 実行結果

Rust試験230実行と、実Chromiumでの証明、実Chromium・OpenSSHでの手動ヘルパーが成功した。待受の10件は共用ヘルパー試験と重複する。起動確認は3コマンドが成功した。製品側の操作WSへ結線する前の既存dead_code警告はreleaseログに記載した。

## 起動確認

```text
Previous HEAD position was d535683d test(preview): verify the browser proof stays out of process logs
HEAD is now at 96997c4b fix(preview): reject IPv6 literal parents before issuing proof
smoke: 20261122-native-web-preview-loopback-proof
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && /home/asaomaro/.cargo/bin/cargo fmt -- --check
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && ./scripts/smoke --preview-loopback-proof

running 11 tests
i..........
test result: ok. 10 passed; 0 failed; 1 ignored; 0 measured; 32 filtered out; finished in 0.01s

Chromium rejected the other parent and delivered one matching proof; Rust accepted it once.

running 4 tests
....
test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s


running 43 tests
............i..............................
test result: ok. 42 passed; 0 failed; 1 ignored; 0 measured; 0 filtered out; finished in 3.52s


running 4 tests
....
test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.66s


running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s


running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s


running 26 tests
..........................
test result: ok. 26 passed; 0 failed; 0 ignored; 0 measured; 81 filtered out; finished in 0.00s


running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 5 filtered out; finished in 0.00s


running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 9 filtered out; finished in 0.00s


running 65 tests
.................................................................
test result: ok. 65 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.13s


running 81 tests
..................ii.............................................................
test result: ok. 79 passed; 0 failed; 2 ignored; 0 measured; 1015 filtered out; finished in 6.41s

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
$ test -z "$(git -C /tmp/soda-native-live-external-omw5fkrr/worktree status --porcelain)"
smoke: pass (exit 0, 3 本)
```
