# 検証記録 · 通常CLIの既存shell起動

## T1 coding中の限定検証

root実行 `python3 .git/aidev-notification-fixtures/agent-start-primary/run-cli-v1.py`、base b4802abe/dirty T1。protocol/management/CLIを担当者とsourcefreezeし、これらに依存しないserver/PTY編集とは対象を分離した。既存release target、実UID/私有HOME/tmp/XDG、資格はfixtureだけ。

- protocol no-default-features lib check exit0。
- protocol json agent_start filter 1PASS。
- management client lib 21PASS。
- sodactl bin agent_start unit 1PASS。
- actual CLI agent_start_cli 3PASS（複数の送信不確証・保持・準備失敗のfixtureを含む）。
- 配布sodactl release build exit0。

logger exit0/109.770s、計26unique Rust PASS。raw `evidence/cli-v1.{json,log}`。サーバー・PTY/ownerと正式smokeはまだ未検証、T1未完了。既存vendor警告とfixture内の未使用helper警告は記録のとおりでエラーではない。

## 失敗の証跡
この限定runでは失敗が発生していない。

## 起動確認（smoke）
T2後にcommitted外部worktreeで実行予定。未受入。

## 未検証の穴
server/PTY所有・実書込・正式結合はT1継続/T2/testで確認する。この時点の26PASSで起動操作全体を受入済みとはしない。

## T1 server-v1 compile失敗

PTY InputGate新並行1PASS後、server新filterのcompileでE0624。owner child内pub(super)のstart_inputがHub siblingから見えない。新WS/PTY実行は未到達。この失敗は機能試験成功やnegativeに数えない。

```text
$ cargo test --release --locked -p sodashitsu-server --lib shell_start_
error[E0624]: method `start_input` is private
   --> crates/server/src/runtime/panes/agent_start.rs:279:14
    |
279 |               .start_input(proof.clone(), sequence, vec![3], 0, receipts.clone())
    |                ^^^^^^^^^^^ private method
    |
   ::: crates/server/src/runtime/panes/owner/agent_start.rs:15:5
    |
 15 | /     pub(super) async fn start_input(
 16 | |         &self,
 17 | |         proof: Arc<Proof>,
 18 | |         sequence: u64,
...   |
 21 | |         receipts: Arc<Receipts>,
 22 | |     ) -> Option<Outcome> {
    | |________________________- private method defined here

error[E0624]: method `start_input` is private
   --> crates/server/src/runtime/panes/agent_start.rs:303:37
    |
303 |                           let _ = run.start_input(proof, sequence, line, 1, receipts).await;
    |                                       ^^^^^^^^^^^ private method
    |
   ::: crates/server/src/runtime/panes/owner/agent_start.rs:15:5
    |
 15 | /     pub(super) async fn start_input(
 16 | |         &self,
 17 | |         proof: Arc<Proof>,
 18 | |         sequence: u64,
...   |
 21 | |         receipts: Arc<Receipts>,
 22 | |     ) -> Option<Outcome> {
    | |________________________- private method defined here

```

raw/evidence server-v1.{json,log}。可視性をpanes内へ限定したまま修正予定。

## T1 server-v2 限定実行（配布build継続中）

rootがstart_inputの可視性をpanes内へ修正した候補で実行。server shell_start_3PASS（私有実shellのWS引用argv+二段、receipt状態、quote）、outertimeout1PASS、既存keys4PASS、manualowner1PASS、Localmutex回帰1PASS、fork1PASS。server11uniqueに前runPTYgate1、CLI26を合わせT1は38unique RustPASS。配布Sodaのビルドは現在実行中。この時点では正式実CLI結合/段間介入の受入を主張しない。

T1 server-v2 completed exit0/453.877s、11unique serverPASSと配布Soda buildPASS。PTY1/CLI26を加えunique38。固定pairをcandidate-manifest.jsonに一度記録、source_commit626f732e（Rust sourceはビルド開始から不変更、commitは同一bytes）。T2 root ASTはsmoke moduleと生成Python literal2件pass、shell sh-nも行う。正式runtimeは次工程。
