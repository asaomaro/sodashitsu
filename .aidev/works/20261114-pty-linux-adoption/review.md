# 点検記録

requirements R1 CHECK ok/FINDINGS0。design R1 CHECK ok/FINDINGS0。内部整合のみ。原典/registry/API一次照合とsync/async probeはroot。

architecture R1 CHECK ok/FINDINGS0。tasks R1 CHECK ok/FINDINGS0。coverage5/5 gap0。T1 root auditは新registry dependency socket2だけ/既存versionとchecksum不変/Tokioへsocket2追加だけを確認（t1-dependencies.json）。test-only段階の非test libはoptional依存未使用の警告があり、T2 activationで実際に使用する。Prepared writer/notificationsもT2で使用するため現在のunitではdead-code警告がある。抑制attributeや成功の偽装で隠さない。FD失敗testは他test runtimeのreactor FD増減から独立するよう全PTY creatorをasync mutexで直列化し、TTY FDだけを数える。全FDの最終回収は外部isolated fixtureでも後続検証する。

## タスク点検ログ

T1 R1 CHECK ok/FINDINGS0。model/依存とtest-only owned核のFD/unsafe/pre_exec/ownership/geometry/env/失敗経路を独立点検。6allfeatures/3defaultとsync/async実子probe成功、root依存audit完了。
