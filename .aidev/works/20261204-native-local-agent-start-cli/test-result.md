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

## 正式起動確認（committed外部worktree、一回）

HEAD3887996a、candidate-manifestの固定pair（source626f732eからRust不変更）。実UID/privateHOME/tmp/XDG・state・loopback、同HEADの作業フォルダ外worktree。exit0/1.796s。config bytes/mode exact復元、root/worktree同HEAD・product不変更、既存node_modules symlink保持。

```text
smoke: 20261204-native-local-agent-start-cli
$ cd /workspaces/sodashitsu-local-work-smoke-dec04 && ./scripts/smoke --agent-start-cli
ok agent start: real shell argv/line edit/ready, busy refusal; raw emulated shell interrupt/manual guard
smoke: pass (exit 0)
formal checks: same committed HEAD, unchanged product, fixed binaries, original config restored
```

- AC1 pass: 本物Bashで未完了入力を捨て、特殊文字/空/日本語argvをfakeCodexが一回だけ受領、二段writtenと同instance idleを確認。T1実WSはClaude側program解決と引用argvを確認。曖昧/停止/自pane拒否の不変更解決・自己判定は既存native helperを一次照合し、無関係全面再試験をしない。
- AC2 pass: 新master同期PTY1、outertimeoutと段別receipt/実WS、既存manual/Local/keys/forkを限定実行。正式guardケースではbash名の私有rawreceiverに物理CtrlCが届いたことへ同期し、通常WS manual accepted後 firstwritten1/secondunwrittennull・本文無しを確認。rawreceiverは行編集の保証には使わず、実Bashpositiveと区別する。
- AC3 pass: actualCLI fixtureの未検出/unknown/最初の同instance/別engine/交代/期限/auth/runの結果保持と、正式のidle/followup同UUID。個別起動と子のOS因果は保証しない。
- AC4 pass: protocol/CLI入力制限と受領相関、安全JSON/終了コード、no-default check、管理client21、実shell引用。
- AC5 pass: 上記正式一回、手順/入口/cross点検済。

最終予定の受入件数はRust unique38 + 正式smoke1 =39。失敗compileの履歴はserver-v1に保持。元のcoding中未検証のserver/PTY/実結合/段間manual代表は上記で閉じた。残る制約は既存shell標準設定・Linuxローカル・fakeprovider検証（実モデル/アカウント/他OS/vi/custom/trapは未検証/対象外）。全てのOS介入順の網羅的検証とは主張しない。
