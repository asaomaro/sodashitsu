# 点検記録

## Tasks R1
CHECK: findings
FINDINGS: 1
- [should] AC定義の入力文書/節への参照が本文にない。 — 根拠: tasks.md 実装方針/各AC欄 [conv:-]
修正前report1、冒頭に親requirements/tasks/design/architectureの相対参照を明記した。scope/依存/検証方針不変。

## Tasks R2
CHECK: ok
FINDINGS: 0
親AC/仕様の参照補足と6taskの内部整合を再点検し追加指摘なし。

## タスク点検ログ
### T1 R1
CHECK: ok
FINDINGS: 0
private endpoint/held Flock/kernel UID proof/actual IO lease/identity cleanup差分を独立点検し指摘なし。normal12（endpoint9/cleanup3）成功、10guardを個別compile→指定named FAILED→bytes/SHA復元、復元後normal12とfmt成功。生出力/復元hashはnegative/t1-results.jsonと各log。actual第二UID process/実Auth/CLI入口は未受入で、T1をbridge全体完成として扱わない。

### T2 R1
CHECK: findings
FINDINGS: 1
- [must] raw collision拒否がnormal→Bridgeだけで逆順が無く、entropy異常で一般IssueSessionが現Bridgeと同raw文字列を保存すると一般Cookieへ昇格する。 — 根拠: auth/state/bridge.rs factory、auth/worker.rs::issue [conv:-]
修正前report1。両発行側のactual Auth state guard内でraw normal verifier衝突を拒否し、逆順回帰を追加する。

### T2 R2
CHECK: ok
FINDINGS: 0
R1逆順衝突のactual state guard/immutable normal verifierと回帰を独立再点検し追加指摘なし。Normal default auth unit23（新Bridge17を含む）＋native auth_lifecycle17/auth_values6＝46 passed/0 failed/0 skip。auth-only feature check/fmt成功。T2 successful guard14件（R1修正のreverse raw1＋他13）をactual compile/named FAILED/exact復元で確認し、生出力/復元hashはnegative/t2*-results.jsonと各log。T4/T5のactual owner/期限timer/startup未結線を引き続き未受入とする。

### T3 R1
CHECK: findings
FINDINGS: 1
- [must] actual HalfClose writeが終わる前にpeer Close/host abortがclosingを立てると、half_close_writtenが!closingを理由に失敗し正常link全体をInternalで閉じる。 — 根拠: runtime/bridge/mux/driver.rs writer、machines/flow.rs::half_close_written [conv:-]
report1後、HalfClose開始/実完了を分離し、closing後も開始済みwriteを記録する。actual Unixでwrite完了通知を遅延しCloseを先行させる回帰を追加する。

### T3 R2
CHECK: ok
FINDINGS: 0
HalfCloseの開始/実完了分離とclosing中の実write保持を独立再点検し追加指摘なし。Core43、bridge26（endpoint9/IO2/mux15）passed、fmt成功。5guardを個別compile→指定named FAILED→exact bytes/SHA復元し、negative/t3-results.jsonと各生logへ保存。正常EOF/actual peer consume/cold reader/window fairnessの回帰を含む。Exit.physical_joinedはphysical IOだけで、virtual service/broker/permitの実joinはT4/T5で別途所有する。

### T4 R1
CHECK: findings
FINDINGS: 2
- [must] detachがDetachedを公開してから旧WS失効を通知し、その隙間にresumeした新leaseまで同secretの通知で失効する。 — 根拠: runtime/bridge/realm.rs::detach/resume [conv:-]
- [must] resumeがtable lock前のInstantを期限判定に使い、lock待ちでgraceを越えても再接続を許す。 — 根拠: runtime/bridge/realm.rs::resume [conv:-]
修正前report2。失効通知中はDetachingとしてresumeを拒否し、guard外通知完了後にのみDetachedを公開する。resumeの時刻はactual table guard取得後に採る。実失効通知をgateする回帰と、actual lock待ちを期限超過させる回帰を追加する。

### T4 R2
CHECK: ok
FINDINGS: 0
R1のactual Detaching/guard外失効完了/Detached公開と、table取得後の時刻・peer確認を独立再点検し追加指摘なし。復元後bridge42（endpoint9/IO2/mux15/realm8/service2/実service5/summary1）passed、Core44とnormal transport1成功、fmt/diffcheck成功。T4 successful guard23（初期server17/Core4＋R1回帰2）は各actual compile/named FAILED/exact SHA復元。T5のnormal起動/CLI入口/最終cleanup順序とdeadcodeallow除去は引き続き未受入。

### T5 R1
CHECK: ok
FINDINGS: 0
actual Server.start/physical-virtual drain→accepted broker/Auth/FileIO join→endpoint identity cleanup、fixed soda bridge/current-thread/stdin取消/Hello照合、private OwnedFdの単一unsafe登録箇所を独立点検し指摘なし。復元後bridge46、binary_args1 passed、actual debug server2＋positive bridge3＋reject7 process成功。CLI最大2threads/stdin-open peer EOF終了/PTY run継続/UUID維持/old boot realm拒否/long UTF8 inert directory。7guard（Rust6＋actual rebuilt current-thread process1）が各compile/named FAILED/exact SHA復元、build/fmt/diffcheck無warning成功。生log/fixture/hashはt5-*とnegative/t5*-results.json。T6の正式release/外部target/cross/fresh finalは未受入。

## Cross R1
CHECK: findings
FINDINGS: 1
- [must] queued Openedのwriter待ちにpeer Close/summary失効が先行するとFlowがclosingとなり、後続Flow::openedが失敗してphysical link全体を閉じる。 — 根拠: bridge/link.rs::Open、mux/driver.rs::next_work、machines/flow.rs::opened [conv:-]
修正前report1。受付済みOpenの確認と実Open/Opened writeの所有をclosingと整合させ、取消後のactual acknowledgementで権限を復活させず、当該channelだけを閉じる。writerを実際に待たせてpeer Close/host abortを先行させる回帰を追加する。

## Cross R2
CHECK: ok
FINDINGS: 0
Openingのactual ackと取消/拒否を横断再点検し追加指摘なし。Core46/bridge48 passed、fmt/diffcheck成功。Cross修正は5logical guard/6variants（queued actual Unix/純Coreの両方を含む）でcompile/named FAILED/exact SHA復元。子累計64logical/65variants。T6恒久入口にprivate identity cleanupのpersist3も含め、正式release/current全lib/関連native回帰はtest工程で一度外部targetへ実行する。

### T7 R1
CHECK: ok
FINDINGS: 0
同一poll内の正常realm owner終了/monotonic status確認、actual StopReport/identity cleanupとcfg(test)順序制御を独立点検し指摘なし。旧branchのcompile/named FAILED/exactSHA復元、復元後bridge49、対象display回帰1 passed。子累計65logical/66variants。正式全体は修正commitから再実行し、R1失敗を消さない。

## ラウンド 1（独立fresh final）
CHECK: findings
FINDINGS: 2
- [must] summaryの送信後待機がSource/realm/serverだけでpeer channel Closeを観測せず、Source idle時にjob/slotが残ってclosing deadlineで正常linkを落とす。 — 根拠: runtime/bridge/summary.rs::run、mux/driver.rs::deadlines [conv:-]
- [must] 検出したactual保存root identity/mode/server.lock破損をnew linkだけの失敗として捨て、既存realm/WS/current authorityとbridge受付が残る。 — 根拠: runtime/bridge/service.rs::accepted/run、tasks.md 実装方針 [conv:-]
指摘を修正前に記録。summaryは実channel closingも待ち、namespace検出はbad peerと分けてactual authorityを失効する。修正は独立点検・旧guard陰性・関連/外部正式再検証後に再reviewへ渡す。

### T8 R1
CHECK: ok
FINDINGS: 0
summary実Close/HalfClose分離、namespace実失効、取消後とFS完了後の通知所有/有限8monitorを独立点検し追加指摘なし。復元後bridge54 passed、5guardはcompile/named FAILED/exactSHA復元。累計70logical/71variants。正式外部R3と前回2mustのfresh再reviewは後続で行う。

## ラウンド 2（同独立context・前2mustと修正差分）
CHECK: ok
FINDINGS: 0
summary実Close/HalfCloseとnamespace実失効・取消/FS完了後の通知所有により前2mustは解消。T9の仮想clock試験の実child事前終了も再点検し追加指摘なし。正式外部R4はcommitted9c63fe7、Rust540/0failed/0ignored＋actualprocess12=552成功、外部tracked clean/config32exact復元。coverage15/gap0、strict verify OK。通算review must2/should0/nit0は修正済みの履歴として残す。walkthroughを備え、A SSH/proxy/Vueとactual第二UID/他OS/正式性能は受入を広げず次へ進む。
