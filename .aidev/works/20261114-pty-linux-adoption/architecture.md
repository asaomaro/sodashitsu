# 構造設計: Linux PTY

## アーキテクチャ概要
公開handleは有界channelとprivate masterの制御だけを持ち、leader/groupの所有は単一supervisorへ置く。OS準備/所有、read/write、終了の3責務を分離する。

```mermaid
flowchart TB
  Caller[caller] --> API[Pty handle / ExitObserver]
  API --> Input[bounded input packets / O1 counters]
  API --> Pause[pause watch / stop watch]
  API --> Geometry[master geometry ioctl]
  Input --> Writer[writer readiness task]
  Pause --> Reader[reader permit + readiness task]
  Reader --> Output[bounded output]
  Output --> Caller
  Spawn[owned spawn / private AsyncFd] --> Writer
  Spawn --> Reader
  Spawn --> Owner[supervisor owns Child + GroupGuard]
  Pause --> Owner
  Owner --> Closing[cancel writer / unpause drain]
  Closing --> Report[ExitReport watch]
  Report --> API
```

## コンポーネント / モジュール
- `crates/pty/src/model.rs`: Geometry/SpawnSpec/Limits/Capabilities/error/report。validationはOS操作前。IO/runtimeへ依存しない。
- `lib.rs`: 公開再exportとcfg選択。process+Linuxの実装、それ以外はunsupported.rsの同じAPI。新crate/lockは既存terminalやextension wireへ依存しない。
- `linux/owned.rs`: openpty/atomic CLOEXEC/nonblock/FD複製、signalのparent準備/pre_exec、private AsyncFd register、SIGCHLD購読、GroupGuard/OwnedChild。生FD/childはpublicに返さない。field drop順はGroupGuard→Child。WNOWAITのEINTRは同じ非blocking検査を再試行し、最後のsignalまでPIDを未回収で固定する。
- `linux/io.rs`: InputPacket/Counter drop guardとreader/writer。read/write taskはChildを知らずgroupへsignalしない。fault送信は最大2件のchannel。Queued packetの残bytes/chunkはdropで必ず減る。
- `linux/mod.rs`: 公開Pty/ExitObserver実装、spawn後IO tasksを起動し単一supervisorをspawn、制御/queueの受理。private masterはArc<AsyncFd<OwnedFd>>でhandleと必要IOtaskが共有/複製するが、外へFD参照を出さない。
- `linux/supervisor.rs`: SIGCHLD/stop/faultを待ち、closed flag→writer cancel/reader closing→TERM/grace/KILL→disarm→wait/drain deadline→report。read taskのEOFだけでleaderを終了しない。
- `unsupported.rs`: process feature無し/非Linuxはcapability false・spawn Unsupported。成功した空PTYを返さない。
- tests/linux.rs/fixture child.py/example pty_smoke: 開発専用の実PTY試験。Pythonはfixture言語で製品の常駐PTY依存ではない。

## インターフェース / データモデル
公開signature/limits/reportはdesignを正典とする。private `Prepared`はspawn前の登録済master/read/write FDを所有し、`OwnedChild`は未回収std Child・事前登録済みSIGCHLD購読とgroup guard。Spawn失敗ならPrepared/Command/FDがdrop。Childが生まれて以降はGroupGuardでunwind時もgroupを停止し、事前登録済みSIGCHLDとstd Childを非blocking待機taskへ移して回収を続ける（所有失効時は移さずIDを操作しない）。spawn後のTokio登録は行わず、ID再利用後の追加signalを避ける。

Pty handleはCloneしない。try_writeはbounded permit取得→Vec copy→InputPacket counter retain→send。writerは送信ごとにremaining counterを減らし、packet dropで残分とchunksを解放する。output Vecの再帰cloneや無制限bufferはない。ExitObserverのcloneは観測のみで、callerが保持するwatch参照はcallerの責務。

## 処理フロー / 所有シーケンス
```mermaid
sequenceDiagram
  participant API as Pty
  participant S as supervisor
  participant G as GroupGuard
  participant C as Child
  participant IO as IO tasks
  API->>S: stop watch / drop
  S->>IO: closed / cancel writer / unpause reader
  S->>G: check WNOWAIT ownership, TERM
  S->>S: grace within shutdown deadline
  S->>G: check WNOWAIT ownership, final KILL
  G->>G: disarm all further group signals
  S->>C: try_wait / SIGCHLD after final signal
  S->>IO: join/drain until same deadline, else cancel/abort
  S->>API: report reaped/drained/errors/timeout
```

readersはread permit/readiness/pause/cancelをselectし、pauseへの変更やclosingで取消可能にする。closing中はpauseを無視してdrainし、outputが満杯ならdeadlineで不完全を報告する。FDはIOtask join/abort後、reportを出す前にprivate master slotから解放する。handleが残ってもFDを残さず、Controls Dropでも同じslotを解放する。runtimeが終了する前にstop/ExitObserverを待つのはcallerの責務。

## 設計判断
新しいOS brokerやprocess共有層は作らず、Linuxのopt-in primitiveへ閉じる。現在のextension-hostの所有原則を参考にするが、NDJSON/承認/拡張APIへの依存は導入しない。polling loop/専用OS threadを増やさず、Tokio readiness/task/channelでidleを待つ。境界が複数で所有状態も非自明なのでarchitectureを独立点検する。

## tasksへの申し送り
小〜中規模の共同検証が必要なadapterなので過剰なsubtask層は使わない。まずmodelとtest-only owned Linux coreでFD/unsafe/pre_exec/groupを独立点検しlocal commitする（公開Pty APIはまだ出さない）。次にowned coreを製品へactivateし、IO/supervisor/公開API/unsupportedを共同compileして結線、独立点検する。実子matrix/回帰/負対照/smokeと文書・依存監査を続け、cross/fresh最終reviewへ進む。
