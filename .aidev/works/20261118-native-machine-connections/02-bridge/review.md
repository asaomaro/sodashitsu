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
