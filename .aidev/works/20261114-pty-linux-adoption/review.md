# 点検記録

requirements R1 CHECK ok/FINDINGS0。design R1 CHECK ok/FINDINGS0。内部整合のみ。原典/registry/API一次照合とsync/async probeはroot。

architecture R1 CHECK ok/FINDINGS0。tasks R1 CHECK ok/FINDINGS0。coverage5/5 gap0。T1 root auditは新registry dependency socket2だけ/既存versionとchecksum不変/Tokioへsocket2追加だけを確認（t1-dependencies.json）。test-only段階の非test libはoptional依存未使用の警告があり、T2 activationで実際に使用する。Prepared writer/notificationsもT2で使用するため現在のunitではdead-code警告がある。抑制attributeや成功の偽装で隠さない。FD失敗testは他test runtimeのreactor FD増減から独立するよう全PTY creatorをasync mutexで直列化し、TTY FDだけを数える。全FDの最終回収は外部isolated fixtureでも後続検証する。

## タスク点検ログ

T1 R1 CHECK ok/FINDINGS0。model/依存とtest-only owned核のFD/unsafe/pre_exec/ownership/geometry/env/失敗経路を独立点検。6allfeatures/3defaultとsync/async実子probe成功、root依存audit完了。

T2 root検証: Linux process opt-inの公開APIとunsupported、bounded packet/drop counter、pause/closing watch、supervisorをactivate。15allfeatures/4defaultとclippy -D warnings成功。実子のnormal exit/Drop/TERM無視/raw ff00往復/pause-resume/input Full/TooLarge/cancel counter/EOF後も生きているleaderを検証し、report前master解放を確認。T1のtest-only警告はactivationで解消。D4のmaster slot/3状態guardにより所有とdescriptor寿命を明示した。

T2 R1 CHECK findings/FINDINGS2（修正前にreport）。
- [should] Interrupted read/writeをnative終端IO障害へせずcounter不変で再試行する — 根拠: crates/pty/src/linux/io.rs read_ready/write_ready [conv:-]
- [should] OwnershipLostでもIO deadline超過をtimed_outへ独立反映する — 根拠: crates/pty/src/linux/supervisor.rs timed_out判定 [conv:-]

追加root一次読解: Tokio1.54.1 process/unix/mod.rs build_childはstd Child生成後のpidfd/signal登録でErrとなり得る。現在のTokio Command::spawn成功後にだけGroupGuardを作ると、その失敗窓の子を所有できない。D5でstd Child＋事前SIGCHLD購読/自前の非blocking回収へ変更し、spawn後の失敗窓を無くす。これは独立点検件数へ混ぜずrootの追加発見として記録する。

T2 R1の2should対応: read/write readinessのInterruptedは同じFD/bytesのまま再試行し、実raw往復の注入回帰を追加。io finishはdrained/timed_outを独立に返し、OwnershipLostでも飽和queueのdrain期限をreportする。3箇所＋最終timeout式のfix-only負対照は狙ったruntime failure/再build/exact復旧/positive成功。D5のstd Child所有とDrop非blocking回収も実子で追加検証し、修正後18tests/clippy成功。r5 compile/clippy失敗rawもtest-resultへ全文保持。

T2 R2 CHECK ok/FINDINGS0。2shouldの解消と、D5で変更したstd Child/pre-spawn登録/GroupGuard/非blocking回収/FD/取消/queueの全不変条件を独立再点検。taskcheck上限2回内で完了。修正後18allfeatures/4defaultとclippy-Dwarnings成功。

T3 root確認: 6実PTY casesでTTY/session/foreground/cwd/argv/env（非UTF8含む）/FD継承、pixel/WINCH/invalid resize不変、paused bulk262144bytesの逆圧とresume後完全一致、nonreading入力上限/取消残量、TERM無視leaderと通常同group子孫停止、signal/codeの区別を検証。release新--pty smokeでは親のignored HUP/INT・blocked TERMを子でリセットし、成功/失敗反復で全FD数不変を検査。grandchildは停止を確認し、zombieの回収は新親の責務でadapterのleader_reapedと混同しない。T3はtest/smokeのみでcross/finalへ。新example作成途中のmanifest/fmt失敗rawも保持。
