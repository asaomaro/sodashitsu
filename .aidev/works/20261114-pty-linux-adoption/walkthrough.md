# レビューガイド: Linux PTY

## 変更概要 / 目的
process opt-inのLinux raw PTY primitiveを独立採用する。server/TUI/finite terminalのlive結線や他OSを完了扱いしない。詳細API/上限はdocs/pty.md。

## 重要ポイント
`linux/owned.rs`はatomic CLOEXECのOwnedFdをprivate AsyncFdへ登録する。IO/signal登録を全て済ませた後、std Command::spawnを最後のfallible操作として子を起こす。pre_execは親で用意したsignal action/mask・setsid・TIOCSCTTYだけ。publicへraw FDやChildを返さない。

GroupGuardはHeld/Lost/Disarmedを区別する。WNOWAITでPIDを未回収に保ち、最後のgroup KILLを送ってからだけtry_wait/SIGCHLDで回収する。Drop/期限に未回収なら既存購読とstd Childを回収専用taskへ移し、追加signalはしない。LostならそのIDへwait/killしない。

`linux/io.rs`はoutput permit前にreadせず、inputはpermit取得後だけcopyする。packet Dropがpartial/cancel後の残bytes/chunksを解放する。pause watchの閉鎖をbusy loopへしない。Interruptedは同じbyte位置のまま再試行する。

`linux/supervisor.rs`はstop/fault/終了の後、writer取消・reader drainとTERM/grace/KILL/reapを同じdeadlineで進める。OwnershipLostでもIO timeoutを隠さない。IOtaskとmaster slotをreport前に解放し、handleが残ってもFDを保持しない。

## 所有と終了のフロー
```mermaid
flowchart LR
  API[Pty handle] --> Q[bounded input/output]
  Q --> IO[readiness IO tasks]
  API --> Stop[stop watch]
  Stop --> Guard[supervisor / unreaped leader]
  Guard --> Last[TERM / grace / final KILL]
  Last --> Reap[disarm / try_wait + SIGCHLD]
  Reap --> Drain[IO deadline / close master]
  Drain --> Report[typed ExitReport]
```

## 検証 / リスク
18unit＋6実PTY matrixを含むworkspace272tests/51suites、default-only unsupported1件でunique273。fmt/clippy/default/release、外部committed14smoke成功。T2の2shouldはEINTRとOwnershipLost時IO期限を修正し、fix-only負対照の狙った失敗/再build/exact復旧/positiveを保持する。rootはfrozen sourceとpublished cache archive/manifest/lock/hashを確認した。

runtime停止前に全PTYのstop/ExitObserverを待つ前提がある。IO満杯でcallerが読まなければ期限で残出力を打切る。通常groupの子孫停止が対象で、setsid逃避のsandbox保証は無い。leader_reapedは直接子だけ。正式性能/他OS/製品保存とPTY結線は後続、extension-host側の同型spawn窓もD7で次workへ残す。
