# 構造: process transport

## アーキテクチャ概要

```mermaid
flowchart LR
  caller[明示的な呼出側] --> handle[Process handle / Completion]
  handle -->|有界 input queue / permits| writer[async writer]
  writer --> stdin[child stdin]
  stdout[child stdout] --> lines[LineReader / async reader]
  stderr[child stderr] --> err[bounded byte reader]
  lines -->|有界 packet| caller
  err -->|有界 packet| caller
  handle -->|stop / drop| supervisor[Linux supervisor]
  writer -->|fault| supervisor
  lines -->|fault| supervisor
  err -->|fault| supervisor
  supervisor -->|cancel / deadline| writer
  supervisor -->|cancel / deadline| lines
  supervisor -->|cancel / deadline| err
  supervisor --> group[唯一所有のchild + GroupGuard]
```

## コンポーネント / モジュール

- process/mod.rs: public types、LaunchSpec、Process/Completion、send/close/drop、queue budgetとchannel生成。OS固有型を外へ出さない。
- process/io.rs: generic AsyncRead/Write task。入力permitsはwrite完了/破棄まで、出力permitsはPacket破棄まで保持する。
- process/linux.rs: spawn/setsid/SIGCHLD/WNOWAIT、group signalとChild.wait、終了report。Linux以外のspawnはUnsupportedPlatform。
- examples/stdio_fixture.rs: 明示的な試験用native child。echo/idle/flood/EOF/ignore-term/descendantsだけを提供。
- examples/process_smoke.rs: 現実のtransportとfixtureを動かすrelease smoke。登録設定やserverへ接続しない。
- tests/process.rs: 上記fixtureとNode fixtureを隔離cwdで動かすintegration test。Nodeパスは開発側が解決して明示する。

## インターフェース / データモデル

Processはstdin sender/stop sender/eof sender/Completion/budgetsを持つ。callerへはstdout/stderr receiverを各1回渡す。
Completionは保存済みExitReportをwatchで配信し、Process drop後も観測可能。
controllerのrunId/approval/scope/registryはこのAPIの外。pidをdomain IDとして扱わない。
LaunchSpecのenvは完全な集合で、transportはambient envを継承しない。

Wiringはsupervisorへ渡すreceiver/sender/closed flag/budgetsをまとめる内部型。
IO cancelはwatch、stopは容量1、faultは容量4、stdinは512/8MiB、stdout64/8MiB、stderr64/256KiB。
待機中のsend/acquire/read/writeはcancelを選択でき、queueが満杯でもstopの制御経路を占有しない。

## 処理フロー / シーケンス

1. listener作成→setsid child spawn→GroupGuardを直ちに装着→pipe/task生成→Processを返す。
2. supervisorだけがwaitidでleaderを観測。SIGCHLD/stop/faultのどれで起きても自分のchild状態を確認する。
3. cleanup開始でsendを閉鎖しwriterをcancel。SIGTERM→2秒grace→SIGKILLをleader未回収中に実施。
4. guardを無効化してからChild.wait。全体3秒期限を使い、reader joinの待ちは最大200ms。
5. 残るtaskをabort/回収しreportを保存。Completionから返す。二度目のstop/waitはgroupへ合図しない。

### Drop / 異常

OwnedChildのfield順はGroupGuard→Child。supervisor/taskが突然dropしても、guardが先に同期SIGKILLしてからChildがdropする。
正常時はgroupの最後の合図後、reapの前にguardを無効化する。
所有喪失(ECHILD)ではguardを無効化し、番号再利用へ合図しない。失敗をreportへ残す。
IO taskはcancel senderの消失でも終了する。managerがpanicしてもdetached IO taskがpipeを保持し続けない。
Tokio runtime消失時の完全reapは保証せず、Drop guardの強制停止と通常stopの完了保証を区別する。

## 設計判断

- SIGCHLD notificationを使い、拡張ごとの常駐threadや5ms pollingを作らない。
- group同一性を守るためWNOWAIT→signal→reapの順序。wait後に同じ番号へ再度signalする方式は採らない。
- stdoutとstderrは別queue。ログsanitize/ring/rate/restart/coalescingは上位controllerへ残す。
- option featureによってcodec利用とprocess実行依存を分離する。tests/clippyはall-featuresで実行し、無効featureのまま成功扱いにしない。

## tasks への申し送り

T1は共通API/IO/budgetとunit境界、T2はLinux supervisor、T3は実process検証/fixture、T4はsmoke/docs。
T1/T2はprotocol/終了安全に関わるためtaskcheck必須。T3/T4のテスト/文書/scriptだけの差分はcross/全体reviewへまとめる。
主担当が原典とOS APIを確認し、別contextは内部整合/実装正確性/規約を点検する。
