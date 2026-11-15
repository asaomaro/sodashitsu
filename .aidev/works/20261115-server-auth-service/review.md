# 点検記録

requirements/design/architecture各R1 CHECK ok/FINDINGS0。内部整合のみ。原典・crypto一次照合はroot。

## タスク点検ログ
### T2 R1
CHECK: ok / FINDINGS: 0。AuthData/ISO profile/secret/error/Cookie/cryptoとpermit所有、依存diffを独立点検。scoped6/clippy/default成功を確認し、原典照合/全体testの重複無し。saltの4MiBはloaded AuthData、64KiBはqueued commandで別budgetとroot確認。

### T3 R1
CHECK: findings / FINDINGS: 1
- [must] worker.rs:31。Reset admissionはlive IDをRequest.reset_idsへ移すが、GuardはState.liveしか通知しないため、queued/active reset中のruntime終了で捕捉IDの失効通知が落ちる。所有をpending/active intentまで延長し、取消試験とfix-only負対照を追加する。 [conv:-]

rootは同じ所有条件をLogout（liveから削除後のsave待ち/失敗）へも広げて修正する。指摘件数は独立T3 R1の1件として記録し、修正前に本記録とCLI reportを済ませた。

### T3 R2
CHECK: ok / FINDINGS: 0。pending/active resetとLogoutのowned notification lease、normal disarm/drop fallback、admissionとReceiver drainのfence、mutex外callback、unpolled guardと取消/失敗経路全体を再点検。scoped24と3fix-only負対照のruntime失敗/exact復旧/positiveを確認。原典/registry/全体testの重複無し。
