# 仕様: opt-in Linux PTY adapter

## 概要
既存lockのrustix-openpty/rustix/nix/TokioでLinuxの独立PTYを提供する。有界byte queueとreadiness IO、単一supervisorの子/group所有を分離する。terminal Sessionへ接続せず、Linux採用結果だけを受け入れる。

## 設計方針
rustix-openpty0.2.0はLinuxでatomic CLOEXECを設定でき、既存依存なので採用する。portable-pty0.9.0は候補として一次調査したが、独自async境界が必要な点は同じで、SHELL補完/追加依存/CLOEXEC後設定を避け今回は採らない。全OS採用を決めたものではない。新crateはdefault features無し、`process`を明示したLinuxでだけ実spawnする。

## 対象範囲
新crates/ptyの公開model/unsupported/Linux owned/IO/supervisor、workspace manifest/lock、開発fixture/tests/example、新smoke --pty/config、docs/pty.md/AGENTS/進捗・親T3。Node/Python製品/Vue/terminal kernel/stateは変更しない。

## 依拠する既存の事実
research F1–F7/research-sources.jsonとprobesを入力とする。frozen PtyBackend.ts/NodePtyBackend.tsのTTY/byte/resize/pause/group境界はroot照合済み。rustix-openpty Linux atomic CLOEXEC、Tokio1.54.1 AsyncFd unsafe registerの不変FD条件、extension-host process/linux.rsのWNOWAIT→最終group signal→Child.waitという所有原則を参照。probeは独立lockでproductionの依存成立を代替しない。

## インターフェース / データ構造
- `Geometry { cols:u16, rows:u16, pixel_width:u16, pixel_height:u16 }`。行列1..4096、pixels0..65535。clone/copy/eq。
- `SpawnSpec { program:PathBuf, args:Vec<OsString>, cwd:PathBuf, env:BTreeMap<OsString,OsString>, geometry:Geometry }`。program/cwdは絶対path、引数/envはshell解釈せず補完なし。TERMはcallerが明示。NUL/不正env keyを拒否する。
- `Limits { chunk_bytes:usize, input_chunks:usize, output_chunks:usize, grace:Duration, shutdown_timeout:Duration }`。default8192/32/32/200ms/3s。chunk1..65536、各chunks1..64、grace<=2s、timeout100ms..5sかつgrace<timeout。最大queue payloadはinput `(input_chunks+1)*chunk_bytes`（active含む）、output `(output_chunks+1)*chunk_bytes`（reader中1含む）。callerがread済みpayloadを保持する量はcallerの責務。
- `Pty::spawn(spec,limits)->Result<Pty,StartError>`、`pid()->u32`、`try_write(&[u8])->Result<(),InputError>`、`pending_write_bytes/chunks()->usize`、`read(&mut self).await->Option<Vec<u8>>`、`resize(Geometry)->Result<(),ControlError>`、`geometry()->Result<Geometry,ControlError>`、`pause()/resume()/stop()`、`exit_observer()->ExitObserver`。途中に無制限queueやlossy UTF8変換を入れない。
- `ExitObserver`はclone可能なwatch観測だけで、`wait(&mut self).await->Result<ExitReport,WaitError>`。`ExitReport { cause,code,signal,leader_reaped,io_drained,group_signal_error,timed_out }`。CauseはExited/StopRequested/OutputClosed/ReadIo/WriteIo/OwnershipLost。観測senderが消えたときはSupervisorGone errorで、成功reportを捏造しない。
- `capabilities()`はcompiled Linux process/pixel_resizeの可否と、adoption/live_handoff=falseを返す。feature無し/非LinuxのspawnはUnsupported。StartErrorはUnsupported/NoRuntime/InvalidSpec/InvalidGeometry/InvalidLimits/Io。InputErrorはClosed/TooLarge/Full、ControlErrorはClosed/InvalidGeometry/Io。

## 振る舞いの詳細
### 起動とFD
IO/signal/time有効のTokio runtimeが前提（runtime無しはNoRuntime）。geometry/spec/limitsを先に検証し、OwnedFdのPTYをatomic CLOEXECで作る。masterはNONBLOCK、必要なread/write複製もCLOEXEC。slave複製をstdin/out/errへ渡し、parentにslaveを残さない。env_clearと指定map/argv/cwdを使う。pre_execはparentで用意したdefault signal action/空mask、setsid、stdinのTIOCSCTTYだけをasync-signal-safeに行う。fd登録等の失敗し得る準備はchild spawn前に行う。

AsyncFd::registerはprivate OwnedFdを所有し、交換/外部close/forgetを許さない専用関数へunsafeを局所化する。失敗時OwnedFdを破棄。publicにraw FD/Innerを返さない。SIGCHLD購読はspawn前、OwnedChildはstd Child生成前に全fallibleなIO/signal登録を済ませ、group guardをchildより先に扱う。

### 入出力 / 逆圧
inputはbounded mpsc permit取得後だけcopy、空inputはopenならno-op、size超過/full/closedは状態を増やさない。成功はqueue受理であり配送保証ではない。writerはpartial write/WouldBlockをreadinessで再試行し、実送信byteをO(1) countersから引く。queued packetのDrop guardが残bytes/chunkを引くため取消/停止/queue破棄でもunderflow/残留しない。

readerはoutput permit取得前にreadせず、chunk_bytes以下でraw readする。pause時は新readを止める（すでにread/queue済み分はread可能）。resumeで再開。EIO/0はslave EOFで、空Vecは配信しない。EOFだけでは生きているleaderを終了扱いしない。入力/出力は別tasks、制御・停止は飽和したqueueを経由しないwatchで行う。resize/get geometryはprivate masterのkernel ioctl、事前検証/closed判定。制御とstopが競合したとき受理済み操作は完了し得る。

### 終了 / 所有
supervisorだけがstd Childと事前登録済みSIGCHLD購読を所有し、waitid WNOWAITで終了観測する。最後のgroup signal前にstd Childのwait/try_waitで回収しない。所有失効ならgroup signalを禁止する。自然終了/stop/IO失敗/出力consumer消失でclosingとなり、新input拒否/cancel writer、readerはpauseを解いて残出力をdrainする。

所有中groupへTERM→grace→KILL、以後signal禁止→期限内にstd Child.try_wait/SIGCHLD待ちで回収する。通常の同group子孫を対象とし、setsid等で逃げた子をsandboxとして止める保証は無い。read/write tasksは同じshutdown deadlineまでfinish、期限なら取消/abortし、report前にprivate master slotもdropしてFDを解放し、io_drained=false/timed_out=true等をreport。output queue満杯のままcallerがwaitだけする場合は残出力が失われ得るので、callerはreadとwaitを並行する。

Dropは停止watchへ要求するだけ。ExitObserverで回収結果を待てる。runtimeを先に閉じる/abortする場合の完全回収は保証せず、callerは全PTYの停止/観測を待ってからruntimeを終える。group guard Dropは最後のbest-effort KILLを行い、PID所有を失ったIDには送らない。期限内にleaderを回収できなければ不完全report、登録済みSIGCHLD購読とstd Childを専用の非blocking待機taskへ渡す（新しいgroup signalは行わない）。所有を失った場合は、そのIDを再度wait/killしない。

## ドメイン固有の考慮
OS PIDはentity UUIDではない。実利用state/pane/認証/稼働serverを使わず独立fixtureだけを起こす。明示stopとview closeの製品結線は後続。初回計画停止方針は維持し、adoption/handoff/broker未対応をcapabilityで明示する。現finite terminal Sessionはliveへつながない。

## エラー処理 / 異常系
spawn failureはFDを閉じ子を残さない。新read/writeはclosedで拒否、Full/TooLargeは無状態変更。nativeIO error/ownership失効/期限超過はtyped reportへ残し、未回収/未drainを成功としない。runtimeのIO/signal/time無効はTokioがpanicし得るcaller前提で、child spawn前に準備する。非Linux/feature無しはUnsupported。

## 受け入れ基準との対応
- AC1: research原典/PtyBackendとsync/async probeを起点に、fixtureでisatty/getsid/getpgrp/tcgetpgrp/argv/cwd/env/geometryを報告しassert。raw ff/00/分割往復を直接byte比較。
- AC2: fixtureの大量連番output/paused output/入力非読取modeを使い、queue/counters上限・Full・resume時連続性・停止応答を検証。実時刻deadlineは余裕付き、exact timingではなく上限/結果を確認。
- AC3: fixtureのWINCH/geometry、invalid resize前後、exit23/合図/close-fds-sleep/無視TERM/同group子孫でshutdown report/FD/inherited FD/通常groupの停止を検証。WNOWAIT ownershipと最終signal→reapの不変をunit/実子とfix-only負対照で検査。
- AC4: rootのfrozen/registry/hash/manifest/lock/license/MSRV/unsafe監査を記録。probeの独立graphとの差を明示し、production graphで実子testsを再実行。非対応capabilityとfinite制約はdocsへ。
- AC5: 重要taskcheck/cross、workspace fmt/clippy/tests/default/release、外部committed全smokeに新--ptyを追加、fresh独立review/修正再review/task単位local commit。親T3を未完了のまま次へ継続。
