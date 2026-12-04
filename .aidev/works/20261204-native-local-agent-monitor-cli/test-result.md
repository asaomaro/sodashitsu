# 検証記録

## T1限定検証

`cargo test --release --locked -p sodactl --bin sodactl agent_monitor::` 新規4件PASS、compile込み16.770秒。unitはpure parsing/typed Reply/encodingのみで実HOME/state/サービスを読まない。rawはevidenceへ収録予定。actualCLI fixtureと正式結合は未実行。

## 未検証の穴

CLI契約fixtureと正式committed別worktreeはPASS。fresh final R1指摘0。strict exit0、固定基準の進捗整合/前回比較PASS。main統合は続くGit操作で実施する。

既存agent_read 2件とgraph_reads 7件PASS。actualCLI4件はfixture側がHTTPヘッダー全体をlowercaseした後、uppercaseの固定cookieを比較して失敗した。送信cookieは正常で製品修正不要。rootの初回置換は整形済み行に一致せず失敗し、直後のCLI再実行も同じ未修正版だった（cli-v2ログを保持）。fixtureのヘッダー名のみcase-insensitive、値はexactへ修正した後に当fixture4件だけを再検証する。

actualCLI修正後4件全PASS（compile込み5.741秒）。新unit4+既存agent_read2+graph_reads7+実CLI4でunique Rust17件。既にPASSしたunit/既存試験は再実行していない。製品3fileはT1独立R1指摘0、追加fixtureはrootが全文読解。新機能なので全guard変異試験は追加しない。

T2はroot全文読解、Python ASTとsh -nをPASS。固定CLIのmain helpに3入口を確認。固定pairの識別はevidence/candidate.jsonへ一度だけ記録。正式runtimeはcommitted別treeで次に一度実行する。

## 正式結合

コミット10b0a739を作業フォルダ外の既存worktreeへ展開し、固定pairと私有HOME/tmp/state、隔離したnet/PID/mountで`./scripts/aidev smoke`を一回実行、7.689秒でPASS。fixture所有のserver・codex名のcatコピー・実PTYだけを起動し、本物のモデル・実アカウントは利用していない。この経路はOSroot祖先所有の受入を試すものではない。所有者検査を含む限定CLIの環境とは区別する。root/WTの同じcommitted HEAD、製品差分なし、配布SHA一致、root configのbytes/mode復元を確認。既存web/node_modules symlinkは保持した。[生出力](evidence/formal.log) [結果](evidence/formal.json) [呼出し](evidence/formal.py)

```text
smoke: 20261204-native-local-agent-monitor-cli
$ cd /workspaces/sodashitsu-local-work-smoke-dec04 && ./scripts/smoke --agent-monitor-cli
ok agent monitor: real authenticated list/read/wait, terminal and run change
smoke: pass (exit 0)
formal checks: same committed HEAD, unchanged product, fixed binaries, original config restored
```

## 受け入れ基準との対応

- AC1: PASS — actualCLIでshell/空/unknownと認識担当を区別、実serverで未報告codexと通常shell/停止paneを照合。
- AC2: PASS — 実PTYの全可視画面と末尾3行を通常CLIで照合。fixtureで全pane prefix衝突と前後別agent/run変更拒否、unitで4096行と制御文字を確認。
- AC3: PASS — 実PTYでunknownからidleの待機、初回idle、working期限、待機中stop/restartを確認。fixtureで別agentIDも拒否。
- AC4: PASS — 通常session/管理WS/HTTP/CA設定の既存共通経路を利用。実server認証拒否、unit引数/予算/鮮度/safeJSON、actualCLI古い/不正Replyを確認。変更したCLIと再利用影響箇所だけunique17 Rust、fmt check exit0。
- AC5: PASS — 上記committed別worktreeの正式一回で全操作の実結合とrun変更不成功、手順を照合。

LinuxローカルCLIの受入に限定する。他OS・SSH・実モデル/実アカウント・性能比較の受入を増やしていない。公開agent UUIDは短期連続観測の識別で永続IDではない。別コマンド間と採取間すべての瞬間の同一性は保証しない。
