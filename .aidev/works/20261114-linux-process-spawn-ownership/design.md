# 仕様: Linux process起動所有の修正

## 概要 / 設計方針
既存Linux supervisor/GroupGuardの責務を保ち、std Childを起こした直後から所有する。Tokio Command::spawnのpost-spawn登録窓を除き、既存pipe taskへはChildStdin/Stdout/Stderr::from_stdで同じ型を渡す。private登録関数を分離し、失敗の全stageを実子で検査する。新しい公開API/依存/設定は追加しない。

## 対象範囲
crates/extension-host/src/process/linux.rs（主）、process/io.rsの必要な内部期限補助、関連unit/実子tests、docs/compat.md/移行進捗/親T4/現work evidence。既存line/rate/log/承認/package/Node/Vue/Python/PTY実装は対象外。

## 依拠する既存の事実
research F1–F7とresearch-sources.json。rootがexact Tokio archive/registryのbuild_child/from_stdを直読。linux.rs spawn/OwnedChild/runにのみChildを所有する箇所があり、IO taskはgeneric AsyncRead/Write（io.rs writer/stdout/stderr）。docs/compat.md:89–96と既存process.rs unread_stdout_and_stderr...で、3秒全体cleanup/timed_outと200ms drain/io_drainedの区別を確認した。既存pub LaunchSpec/StartError/Cause/ExitReport/Processとcfg Linux-not-uclibcを維持する。

## インターフェース / データ構造
公開shapeは変更しない。private GroupGuardはHeld/Lost/Disarmedを区別し、PIDの未回収を保持する。OwnedChildはOption<std::process::Child>と事前登録済みSIGCHLD購読を持つ。std Childをspawnした直後にGuardを作り、その前にfallibleなpost-spawn処理を置かない。

`RegisteredPipes {stdin:tokio ChildStdin,stdout:tokio ChildStdout,stderr:tokio ChildStderr}`とprivate `register_pipes(pid,&mut std Child)->io::Result<RegisteredPipes>`を用意する。`spawn_with_registration`はproductionではこの関数だけを使用し、unitは同じErr経路へ注入できる。hook/失敗stageはpublicやfeature設定へ露出しない。

## 起動と失敗
absolute program/cwdを既存通り検査し、SIGCHLDをspawn前に購読する。std Commandへ元のargv/cwd/env_clear/3pipeとasync-signal-safe setsidを設定する。std spawn成功→直ちにOwnedChild/Guard→3pipe変換→既存channel/task/runへ渡す。変換のどのErrでもOwnedChild Dropが最後のgroup KILLを送り、残るstd pipeをtake/drop、Childと購読を非blockingの回収専用taskへ移す。成功/途中失敗のStartError kindと既存launch境界を維持する。

```mermaid
flowchart LR
  Spec[existing LaunchSpec] --> Signal[subscribe SIGCHLD]
  Signal --> Child[std spawn]
  Child --> Guard[immediate OwnedChild / GroupGuard]
  Guard --> Pipes[register stdin / stdout / stderr]
  Pipes -->|ok| Tasks[existing NDJSON IO + supervisor]
  Pipes -->|Err| Cleanup[owned final KILL / close pipe / reap task]
```

## 終了 / 取消 / 異常系
WNOWAITはEINTRを再試行する。最後のgroup signal前にtry_waitで回収せず、最終signal後Disarmedのときだけstd try_wait/SIGCHLDでreapする。所有失効はLostにし、以後そのIDへwait/killしない。OwnedChild DropはHeldなら最後のKILL、Disarmedの未回収なら待機だけ、Lostなら操作しない。回収taskは追加signal/専用OS threadを作らず、既存SIGCHLDを待つ。未変換std pipeは回収taskへ残さない。

通常cleanupは元のTERM→2秒grace→KILL→reap。EOFで生きているleaderを終了扱いしない。3秒全体deadlineと200ms drain/queue/rateを変えない。200ms drain切れはio_drained=falseで、3秒内なら既存どおりtimed_out=false。全体deadline超過はOwnershipLostでも隠さずtimed_out=true。reapのOS errorを単なるtimeoutと混同しない。manager/IOtaskの取消では既存abort/dropとGuardが働き、runtimeを先に閉じる場合の完全回収は保証しない。callerはstop/Completionを待ってからruntimeを終了する。

所有対象は今回spawnしたleaderと通常同groupの子孫。setsid等の逃避子をOS sandboxとして止める保証は無い。失敗注入testが修正前配置で子を残す場合、テスト自身が捕捉したPIDをWNOWAITでまだ所有することを確認してからKILL/reapし、他PIDや実利用paneへ触らない。

## 検証 / 受け入れ基準との対応
- AC1: private registrarでstdin/out/err段階のErrを実子に注入し、PID再生存/未回収/FDを確認。guard作成を登録後へ戻すfix-only負対照で狙った漏れのruntime assertionを失敗させる。cleanupをassert前に完了し、source exact bytes/hash復旧/positiveを確認する。
- AC2: 既存process/launch/flow/input/request/controllerとNode/native release往復を実行する。全体のbuild/fmt/clippy/test/default/releaseと既存14smoke。既存fixture/公開型/limits/rateは変更しない。
- AC3: std ownedのDrop/ownership lost/EOF/通常終了/TERM無視group/FD失敗の実子とunit、reap前final signalの不変とdeadline helperを検証。既存3s/200msの区別はprocess.rs/compat.mdを基準とし、報告と資料を同期する。
- AC4: root primary archive/source/lock/hashと公開shape差分を照合し、重要taskcheck/cross/fresh最終review・修正再reviewと外部committed14smokeを通す。各task local commit、親T4/全体未完了で次taskへ継続する。

## 構造の採否
既存の単一Linux module内のsupervisor/GroupGuard責務とIO moduleへの依存方向を維持し、repoで既に採用したstd Child所有原則を適用する。公開モデル/新componentの設計は無く、private3値状態とstage/Dropは上記で具体化できるため、独立architecture工程は省略する。
