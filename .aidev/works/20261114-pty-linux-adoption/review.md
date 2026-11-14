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

cross R1 CHECK ok/FINDINGS0。test-only→activation→std Child所有/FD/IO/全体report、実matrix/fixture/release14smoke/docs/capabilitiesをまたぐ不変条件を独立点検。

## 主担当の要件・価値・規約点検
coverage5/5でgap0。AC1/US1は実子のTTY/control session/byte/geometryを直接検証し、pipeへの置換ではない。AC2/US2はqueue/counter/partial/retry/pause/deadlineと実backpressure/stopで制御が戻ることを確認する。AC3はPID所有と直接子回収/通常group停止/FDを実証し、逃避子/runtime寿命/未drainを明示。AC4/US3はroot一次照合とchecksum・Linuxのみのcapabilityに裏付け、未OS/更新/製品結線を未完了のまま維持する。AC5は重要taskcheck/cross/全体checks/外部14smokeを通過し、fresh最終review/着地を残す。

AGENTSの原典/稼働/実state不変更、finite Sessionのlive未接続、Node/Python/Vue維持、root一次照合、負対照raw/再build/復旧、task単位local commit/途中push無しを確認。全体272＋default独自1の273uniqueで重複を除き、前workのkernel/Miriを今回の実行と称していない。T2の2shouldとrootD5発見は修正済みで、extension-host側同型窓はD7の次workへ残す。

FD/unsafe/pre_exec/queue/所有/停止は非自明で複数責務を横断するため、最終指摘解消後にwalkthroughを付ける。人間レビューは未実施。

## 最終レビュー R1

別コンテキスト pty_final_review が e4ff8d4..347f14f と外部smoke/検証記録を全体点検。

CHECK: ok
FINDINGS: 0

must0/should0/nit0。D5後の全所有条件、unsafe/pre_exec、IO/queue/取消、report/FD、実fixture/release入口/capability/docsを独立点検した。主担当の要件/価値/規約点検も通過。人間レビューは未実施。利用者指示どおりlocal着地のみ、途中push/PR無しでD7の次workへ継続する。
