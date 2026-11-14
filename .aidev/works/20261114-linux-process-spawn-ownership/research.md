# 調査: Linux process spawn所有

## 調査の問い
Q1 登録失敗窓と現在の所有。Q2 std Child/pipe変換のAPI。Q3 cleanup/IO期限と互換契約。

## 判明した事実
- F1: rootがTokio1.54.1 archive SHA256=lock checksum、registry process/mod.rsとprocess/unix/mod.rsのbytes=published archiveを確認（research-sources.json）。unix::build_childはstd Child生成後のstdio/pidfd/signal登録でErrを返し得る。現linux.rs spawn:89以降のGroupGuardはTokio spawn成功後だけ作られるため、この窓には存在しない。
- F2: Tokio ChildStdin/Stdout/Stderr::from_std（process/mod.rs:1505–1547）は非blocking設定/driver登録が失敗し得るsafe API。std Childを先にGuardで所有し、3つの変換をその後に行えば、途中ErrでもGuard Dropが働く。現在pipes::{writer,stdout,stderr}はgeneric AsyncWrite/AsyncReadで、変換後の同じTokio pipe型を渡せる。NDJSON/rate/logの処理は変える必要がない（process/io.rs:23/57以降）。
- F3: linux.rs observed_exit/GroupGuardはWNOWAIT/最終signal後のreapを意図し、現Tokio Child Drop/reaperに依存する。既存PTY linux/owned.rsでは同じ登録窓をstd Child・事前SIGCHLD・Held/Lost/Disarmed・try_wait待機へ修正し、Drop時の未回収Childを回収専用taskへ移す（前workD5/実子unit）。この原則をtransport内に適用できる。公開型/依存は変えなくてよい。
- F4: process/mod.rs LaunchSpec/StartError/Cause/ExitReport/Processは既存公開契約。spawn/spawn_limitedとcontrollerのspawn_limited_nowは同じlinux::spawnへ入る。Controllerの最後のauthority fenceは同期spawnの戻りまでで、失敗cleanupのgroup停止要求も戻る前に行う必要がある。元のabsolute program/cwd/env_clear/setsid/3pipeを維持する。
- F5: docs/compat.md:89–96と既存process.rs unread_stdout_and_stderr...のassertは、cleanup全体3秒/timed_out、IO drain200ms/io_drainedの別予算を持つ。未読queueで200msを打切っても全体3秒内ならtimed_out=falseという既存試験を維持する。PTYのIO deadlineと同一の解釈へ変更しない。OwnershipLostでも全体cleanup deadlineが超過したらtimed_outを隠さず、200ms drain打切りはio_drained=falseで表す。
- F6: io.rs IoTasks::finish(:152)は読残し200ms/全体deadline、完了JoinHandle二重poll禁止、task abort/drop cleanupを実装しbool drainedを返す。writer/readersのrate/line/logは既存回帰がある。linux.rs run(:159)のSIGCHLDは現在Controlsにあり、std Childと同じ寿命へ移す必要がある。
- F7: process.rs既存実子はEOF、nonreading stdin、flood stdout/stderr、TERM無視/子孫、receiver閉鎖/held budget等を検証する。process/launch/flow/input/request/controllerのrelease smokeが既にあり、修正後も通す。現workspaceは273unique tests（Linux PTY追加済み）で、次の全体検証で差を記録する。

## 影響範囲
process/linux.rsのprivate ownership/spawn/register/reap、必要なIO deadline観測の内部補助とunit、process実子tests、docs/compat.md/段階台帳/親T4。公開型/新dependencies/Node/Vue/Python/PTY本体/line codecは変更不要。

## 実現性 / リスク
既存Tokio from_stdの型で同じIO taskへ結線可能。登録失敗を注入するprivate hookをunitだけで呼び、実子の停止/回収/FDを検査できる。負対照が子を残す場合は、捕捉した自分の子PIDをWNOWAITで確認してからfixtureだけをcleanupし、assert前に処理を終える。runtimeを先に終了すると完全回収できない制約はPTYと同じ。通常group子孫が対象で逃避子のsandbox保証ではない。

## 実装アンカー
- A1: crates/extension-host/src/process/linux.rs observed_exit/GroupGuard/OwnedChild/spawn/run/reap_before、private Pipe registrarとunit tests。std Commandと事前SIGCHLD、登録Errの所有/回収を結線する。
- A2: process/io.rs IoTasks::finishとcleanup_handles_one_reader_finishing...、必要ならoverall deadline観測だけ補助。200ms drain契約とgeneric IO本体は維持。
- A3: crates/extension-host/tests/process.rs既存実子fixture/Temp/ready/wait、必要な追加failure/FD/ownership tests。native fixtureはsrc/bin/fixture.rsとfixtures/process/*.mjs（原則改変不要）。
- A4: docs/compat.md Linux process節、docs/migration/progress.md、親20261114-rust-migration/tasks.md T4、現work evidence。外部smokeは既存14entrypoints、commands追加は不要。

## 実装時の注意
std Childに残る未変換stdin/out/errは失敗Drop時に即座にtake/dropし、回収taskへFDを持ち込まない。Childを作った後にGuard無しでfallible処理をしない。最終group signal前のtry_wait禁止、LostのIDへ再操作禁止。登録callbackはprivate production関数のみ、test注入をpublic optionへ露出しない。既存の2秒grace/3秒cleanup/200ms drainと全queue/rateは維持する。

## designへの申し送り
既存の単一supervisor/GroupGuard責務内でstd Childへ変更し、公開API/モジュール依存を維持する。登録失敗の全stage、Drop/取消/FDと既存Node/native往復を検証し、修正前配置の負対照で実子の漏れを検出する。
