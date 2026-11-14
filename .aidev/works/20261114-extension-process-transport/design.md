# 仕様: 拡張process transport

## 概要

feature=processで有効になるTokioベースの入出力とLinux supervisorをextension-hostへ追加する。
Node/Rustは明示された実行ファイルとargvで同じtransportを使う。登録拡張を探して起動するcontrollerは作らない。

## 設計方針

- process機能はopt-in。既存line/frame診断がprocess runtimeを使う必要はない。
- 最初のbackendはLinux(glibc/musl、実機はWSL2/glibc)。未実装OSは起動前にUnsupportedPlatform。
- 明示的な絶対program/cwd、args、完全なenvを受け取り、env_clear後に指定envだけを渡す。
- setsidで新session/groupへ起動。leaderをWNOWAITで観測し、groupへの最後の合図を終えてからreapする。
- controllerの承認/環境フィルタ/Node resolver、legacy shell/coalescing/rate/restartは後続。sandboxではない。

## 対象範囲

crates/extension-hostのprocess/{mod,io,linux}.rs、Cargoのoptional dependency、実process tests、fixture/examples、smoke/docs。
既存sodactl frame/lineの挙動と既存fixtureは変更しない。

## 依拠する既存の事実

- 旧起動/停止/queue/stall: source-manifest.jsonのroot/packages/server/src/extensions/ExtensionProcess.ts start/send/flush/sweepGroup/doStop/closeStdio。
- 旧定数: 同root/packages/protocol/src/extension.ts EXTENSION_OUT_QUEUE_MAX_LINES/BYTES、WRITE_STALL_MS、STOP_GRACE_MS/WAIT_MS。
- shell/envと承認責任の境界: 同root/packages/server/src/extensions/extensionLaunch.ts、全体design「拡張ランタイム」。
- 完成済みcodec: crates/extension-host/src/lines.rs LineReader/LineItem。
- async API: Tokio Command/Child/Signal、nix waitid/killpg/setsid（researchの一次資料/ローカルcrate source）。
- WNOWAITでleaderを残してからgroupへ合図できた: waitid-probe.json。この段階でtransport検証済みとは扱わない。
- 本repoのprocess実装は未存在（crates/extension-host配下を確認）。新規追加する。

## インターフェース / データ構造

```text
LaunchSpec{program:PathBuf,args:Vec<OsString>,cwd:PathBuf,env:BTreeMap<OsString,OsString>}
spawn(spec)->Result<Process,StartError> (async, Linux backend)
Process.id()->u32
Process.try_send_line(&str)->Result<(),SendError>
Process.close_stdin() // 受付終了、既に受け付けた行をdrainしてEOF
Process.request_stop() // 非同期要求、複数回可
Process.stop()/wait()->ExitReport (async、再呼出可)
Process.completion()->Completion // handle drop後も終了を観測可能
Process.take_stdout()/take_stderr()->Option<bounded Receiver<Packet>>
Process.buffers()->{input_lines,input_bytes,stdout_bytes,stderr_bytes}
```

Packetはprivateな所有permitを持ち、item()/bytes()で借用する。消費者が保持するpacketもbudgetを占有する。
try_send_lineはraw LFを含む文字列を拒否し、UTF8 bytes+LFをqueueへ渡す。JSON validationはしない。
StartErrorはUnsupportedPlatform/InvalidSpec/Io(kind)。SendErrorはClosed/InvalidLine/TooLarge/Full。
エラーログへprogram/args/env/stdio本文を自動出力しない。

ExitReportはcause、code/signal、leader_reaped、group_signal_error、io_drained、timed_outを持つ。
causeはExited/StopRequested/InputIo/OutputIo/WriteStall/ConsumerClosed/OwnershipLost/ManagerLost。
code/signalを勝手に成功へ置換せず、cleanupの成否は別fieldで残す。
孤立zombieの最終reapはinitが行うため「全groupが消滅した」とは表現しない。

## 振る舞いの詳細

### 起動とI/O

1. Linux以外の能力を先に判定。program/cwdの絶対パスとTokio IO/time runtimeを要求する。
2. SIGCHLD listenerをspawn前に登録。childはsetsid、3pipe、env_clearで起動（kill_on_dropは無効、group guardだけが終了を担当）。
3. supervisorがchildを唯一所有し、writer/stdout reader/stderr readerをasync taskにする。OS threadを拡張ごとに作らない。
4. stdinは512行かつ8MiB。書込中の行もpermitを保持し、write_all+flushを30秒timeoutで監視する。
   queue fullは明示エラー。drop/coalesceを勝手に代替実装しない。
5. stdoutは64KiBずつ読み、既存LineReaderで切り出す。queueは64 packet/8MiB。
   readerのtail最大4MiB、処理中1 packet/1 read chunkはqueue外の有界作業領域。budgetはRSSではない。
6. stderrは4KiBずつ、64 packet/256KiB。stdoutと混ぜない。sanitize/ring/rateはcontrollerが担当する。
7. queue満杯ならreaderは待つ。各待ちはcancelで終了できる。stdoutは16行ごとにyieldする。
8. close_stdinは新規sendを拒否し、受理済み行をdrainしてpipeを閉じる。stopはqueueを打ち切れる。
   send成功はqueueへの受付であり、子側の処理完了ではない。

### 終了と所有権

```mermaid
stateDiagram-v2
  [*] --> Running
  Running --> Closing: close_stdin
  Closing --> Cleaning: leader exit / stop / IO failure
  Running --> Cleaning: leader exit / stop / IO failure / handle drop
  Cleaning --> Done: bounded cleanup + report
```

supervisorはwaitid(Pid,WEXITED|WNOHANG|WNOWAIT)で自分のleaderだけを調べる。
SIGCHLD通知が合流/他child由来でも毎回再確認する。Child.wait/try_waitを先に呼ばない。
ECHILDなどで所有を失ったらgroup guardを無効化し、別PIDへ合図せずOwnershipLostを返す。

Cleaningの期限は開始から3秒。writerをcancelし、groupへSIGTERM、2秒grace後SIGKILL。
最後のgroup合図を終えてguardを無効化してからChild.waitし、残り期限内でdirect childを回収する。
stdout/stderr読残しの待ちは最大200msかつ全体期限内。queue未消費でも期限でtaskをabortしpipeを閉じる。
reap/IO drainが終わらなければfalse/timed_outを明示し、完了したと偽らない。

Dropは停止要求を送る。supervisor自身のdrop/panic/runtime終了ではgroup guardが同期SIGKILLを送り、child dropより先に動く。
一度reap/所有喪失したPIDへguardが後から合図しない。wait/stop再呼出は保存済みreportを返す。
runtimeが終了するとasyncでの完全reapは保証できず、guardは強制終了までを担当する。
外部コードのwaitpid(-1)等による本childの回収は不可。意図的にsetsidで逃げた子孫はsandboxの対象ではない。

## ドメイン固有の考慮

このtransportには承認済み拡張のregistry/scopeがない。server/UIへ接続せず、呼出側の明示したfixtureだけを起動する。
entity UUIDとOS pidを混同しない。OS pid/groupは自分がspawnしたhandleからのみ取得し、外部指定PIDを停止しない。
Node探索は本workで導入しない。テスト用Nodeは絶対パスを明示し、Rust/native実行へNodeを要求しない。
全体の性能予算は維持する。本workではbounded性を検証し、正式CPU/RAM改善は未判定。

## エラー処理 / 異常系

spawn失敗はchildを残さずkindで返す。pipe/taskの異常は有限のfault channelでsupervisorへ通知する。
IO consumerが閉じた場合はConsumerClosedでcleanupする。初めから読まないがreceiverを保持する場合はbackpressureで待ち、stopで打ち切る。
入力write stallはWriteStall。stop期限超過はtimed_outを設定。manager消失時のCompletionはManagerLost/未回収を返す。
stopからgroup合図/reapを繰り返さない。Drop guardはactive ownershipがあるときだけ動く。

## テスト / smoke

- native fixture: echo、分割UTF8/不正行、stdin EOF、idle/no-read、stdout/stderr flood、stdin-close、SIGTERM無視のleader/子孫、自然exit+子孫。
- Node fixture: 明示したNode executableでready/echo/EOF。開発検証ではNode必須とし、欠落を黙ってpassしない。
- queues: 同じcurrent-thread runtimeで512行/8MiB受付、inflight保持、consumeによるpermit解放を確認。
- 未消費output/held packetでもstopでき、drop後もCompletionで回収を観測する。
- writer stall/期限helperはpaused Tokio clockで実時間30秒を待たずに境界検証。実process停止は実時間で検証する。
- formal checksはcargo test/clippy --workspace --all-features、fmt、release buildとprocess feature/example build。
- 外部worktreeで既存frame/line smokeと新process smokeを実行し、実native/Node processを起動/終了する。

## 受け入れ基準との対応

- AC1: 入力は旧sourceのstdio契約とnative/Node fixture。実processのecho/分割/invalid/EOFとstderr分離を検証する。
- AC2: 入力は旧512行/8MiB定数と本設計の受信budget。queue/permit/遅いconsumer/stopの実試験を行う。
- AC3: 入力は旧sweepGroupとWNOWAIT probe、SIGTERM無視/自然exit/drop fixture。leader未回収中にだけ合図する経路と生存processを確認する。
- AC4: 入力はspawn/pipeエラーfixtureとwriter/期限helper。cause/flags、再wait/stop、受付拒否と200ms drainを検証する。
- AC5: 入力はrelease native fixture/process smoke、既存frame/line fixture。外部worktreeで全3入口を起動する。
- AC6: 入力はCargo/実行記録/docs。全feature checks、重要タスク点検/cross/最終reviewを通し、OS/未実装controller/Node依存を明記する。
