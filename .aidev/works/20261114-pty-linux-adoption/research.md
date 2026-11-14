# 調査: Linux PTY採用

## 調査の問い
Q1 原典のOS境界と更新能力。Q2 候補依存/TTY/FD/geometry。Q3 有界非同期I/Oと終了所有。

## 判明した事実
- F1: rootがfrozen HEAD 176b20258b2082fa92b70abebc07e08e3023caef/clean、PtyBackend.ts/NodePtyBackend.tsを直読しhash固定（research-sources.json）。spawnはxterm-256color/明示shell,args,cwd,env、read/write/resize/pause/resume/killとpending bytes/chunks、handoff fd/holdReadingを持つ。Windows ConPTY DLL/既存fd adoptionは別経路。今回のLinux採用だけではこれらを実装済みとしない。
- F2: portable-pty0.9.0はMIT、Rust MSRV宣言無し、safe public traitsでspawn/read/write/resizeの候補になる（docs.rs公式3資料と取得archive/source）。一方Unix実装はopenpty後にCLOEXECを設定し、CommandBuilder::as_commandはSHELL補完も行う。read/writeはblockingで、独自の有界async境界は別途必要。filedescriptor/serial2/nix0.28等を追加する。
- F3: root lockにはrustix-openpty0.2.0/rustix1.1.6/nix0.31.3/tokio1.54.1が既にある。rustix-openptyはMSRV1.63、rustixは1.65、双方Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT。registry src/lib.rsのLinux経路はopenpt/user openへatomic CLOEXECを渡す。非Linuxのlibc経路は同じ保証ではない。rustix::process::ioctl_tiocscttyとtermios::tcgetwinsize/tcsetwinsizeを使用可能。
- F4: sync probe.txtとasync-probe-r2.txtで、実子3FDのTTY=true、sid=pgid=foreground=子pid、初期3×12/pixel108×51→5×17/pixel153×85とWINCH、raw ff/00の往復、exit23、WNOWAITで未回収確認→最終group signal→waitを実測。これはraw/geometryの成立だけで有界queue/全異常系の製品検証ではない。Pythonはlocale coercionでLC_CTYPEを自身で追加した。製品fixtureではLC_ALLを明示して親環境非継承を検証する。
- F5: async試行初回はbuffer reborrow/Option PIDのcompile errorを検出し修正。さらにTokio1.54.1 AsyncFd::newはI/O safety理由でdeprecatedで、現registerはunsafeでFDの不変な生存を要求する（exact registry async_fd.rs:220–248/911以降）。private OwnedFdを移動登録し、FD交換/close/forgetを許さず、登録失敗時元OwnedFdをdropする小境界が必要。docs.rs当該版はweb取得不能、registry sourceをroot直読。
- F6: crates/extension-host/src/process/linux.rsのobserved_exit/GroupGuard/OwnedChild/runはwaitid WNOWAITでleaderを未回収のままgroupへTERM/KILLし、最終signal以降のみChild.waitする。所有失効時はsignalせず、期限内回収/IO drainをreportする。同じ原則をPTYでも保つ。PTY backendをextension NDJSONへ結びつける責務はない。
- F7: Tokio io/mod.rs cfg_net_unix!でAsyncFdがnet featureに属する。net追加でsocket2が必要。孤立probe lockはroot graphと異なり新libc等を解決したため、productionのlock差分/依存licenseは実装taskで別監査し、probeと同一graphと称さない。新wrapperで空読みpollingを導入せずreadiness/queue permit/SIGCHLDを待てる。

## 影響範囲
新crates/pty（API/Linux spawn/IO/supervisor）、workspace member/lock、隔離fixture/tests/example、scripts/smokeの新PTY入口、docs/pty.mdと段階受入台帳。terminal/Node/Vue/Python製品codeは変更しない。

## 実現性 / リスク
Linuxの基本PTYは成立。queue有界性/停止とpause/残出力/PID再利用/Dropとruntime寿命は未実装で、designと実子testsが必要。通常の子孫groupは対象、setsid等で逃げる子をOS sandboxとして止める保証はしない。Windows/macOS/更新brokerは未実証。

## 実装アンカー
- A1: 新crates/pty/src/lib.rs（公開SpawnSpec/Geometry/Limits/Pty/ExitObserver/error/unsupported能力）、Cargo.toml/workspace Cargo.lock。既存workspace依存版を再利用。
- A2: 新crates/pty/src/linux.rs（openpty/OwnedFd/CLOEXEC/nonblock/stdin/out/err/env_clear/pre_exec/AsyncFd/SIGCHLD/GroupGuard/終了）。root直読したregistryおよびextension-host process/linux.rsの所有原則を参照。
- A3: 新crates/pty/src/io.rs（有界input/output/partial write/readiness/pause/cancel/EOF/drain）。research F5/F7。
- A4: 新crates/pty/tests/linux.rs、fixtures/pty/child.py（開発専用）、examples/pty_smoke.rs、scripts/smoke、.aidev/config.yml。実子は独立cwd/env/nonceを使い、今回起こしたPID/groupだけを対象とする。
- A5: docs/pty.md（新）、docs/migration/progress.md、親tasksT3、AGENTS.mdの実装/smoke入口。

## 実装時の注意
FDはprivate OwnedFd/AsyncFdのまま交換/外部close禁止。pre_execはasync-signal-safe syscall/errno変換のみ（signal disposition/mask/setsid/TIOCSCTTY）。parentのfork時点とTTY取得後のsignal状態を試験する。最後のgroup signalより前にChild.wait/try_waitを呼ばない。queue permitを取る前にreadしない、inputはreserve後だけcopy。EIOはPTY slave閉鎖のEOF、ただしEOFだけで生きているleaderを終了扱いしない。

## designへの申し送り
既存root依存のrustix-openpty/rustix/nixとTokioを候補にし、portable追加を避ける案を比較する。非同期handleは有界queue/少数IO tasksとowner supervisorへ分ける。Dropは停止要求のみ、実回収は明示waitで確認し、runtimeを先に終了すると回収保証がないことを明示する。停止でdrainできない場合はdeadline/不完全reportを返す。
