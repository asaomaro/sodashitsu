# レビュー

## タスク点検ログ
- T1 round1 must1: invalid snapshot後もwith_run/非pane allowが成功。全run失効/epoch更新/snapshot_validのadmission barrierを追加し、正常再publishでも古いgrantが復活しない回帰テストを追加。fixだけrevertでnegative-snapshot-revoke.txtの失敗を確認、固定fileをcmp復旧して8tests成功。[conv:-]
- T1 round1 should1: snapshotパス上限検査前のfolder cloneをborrowed str検査へ修正。拒否前の追加大規模path割当を避ける。clippy全workspace成功。[conv:-]

T1 round2: /root/request_raw_taskcheck CHECK ok / FINDINGS0。失効barrierとborrowed path検査を再点検。8testsと全workspace clippy成功。fix-only revert/厳密復旧sha256=10f03797e9a2aa110efdb109c3602e65bdb40542b2e9a4bc80267761fc4a3245。

- T2 round1 must1: transient時にも確定StateLoad::Failを全disabledへ優先。state timeoutは区別して現実行維持。mixed状態の回帰テストを追加。[conv:-]
- T2 round1 should1: forced root探索失敗をtransientへ反映し、新規起動を抑止。real symlink loopで旧binding保持と新規抑止を検証。両fixだけrevertで2件failed、negative-transient-disabled.txt、cmp復旧後files9/model8pass。[conv:-]

T2 round2: /root/request_raw_taskcheck CHECK ok / FINDINGS0。状態破損と一時失敗の区別、root失敗時の新規抑止を再点検。files9/model8とworkspace clippy成功。

- T3 round1 must1: old stopがnew epochのactive/statusを消す競合。stop_cutでepoch/completionを捕捉、旧epochのみretire、statusはState→Registry順で再確認。不正snapshotの遅い後片付けにも同じcutを使う。実phase間の新start試験、fix filterだけrevertのnegative-stop-cut.txt、cmp復旧を保存。[conv:-]

T3 round2: /root/request_raw_taskcheck CHECK ok / FINDINGS0。stop_cut/epoch別cleanup/State取得後再確認/invalid publish cutと新旧childの分離を再点検。lib generation1+runtime6（実32子上限）+model8/files9と全workspace clippy成功。旧transportを含む全extension-host testsも成功。stdin/stdout Ports pumpと所有service cleanupはT4へ。

- T4 round1 must1: scope確認後のqueued panes/owned actionが旧scopeへ届く競合。entryと共にrevision/pane metaを保持し、最終転送承認のfenceで再確認。旧通知を再生成/破棄し、scope依存応答は相関idを保った安全errorへ置換。final guardだけrevertで3件failed、negative-final-scope.txtとcmp復旧を保存。[conv:-]
- T4内検証: handler期限/悪い行floodでio_drainedと実子回収を混同したslot保持を修正（D13）、通常stopでは受信側を捨てず失効後drain（D14）。負対照2件を保存。初回drop counter testはfront/ackの契約を飛ばしたharnessを既存drain helperへ訂正（製品fixではない、t4-initial-drop-counter-tests.txt）。

T4 round2: /root/request_raw_taskcheck CHECK ok / FINDINGS0。final scope fenceとentry metadata所有/coalesce/evict、safe相関error、closed exception、revisionの変更条件/枯渇を再点検。全extension-host131tests/0failed/0ignored、workspace clippy/default check成功。scope送信3件・reader drain・EOF未到達slot解放のfix-only負対照を保存。

- [must][conv:-] controller/runtime.rs:1272 強制root再解決失敗後の通常maintenanceが旧bindingを再利用し非transientへ戻す / 対応: T5 round1で再検証必要flagを台帳に保持し、次の全reconcile入口でforceへ昇格、成功したpassまで解放しない。real symlink loop→通常maintenance→復旧を試験。
- [should][conv:-] controller/runtime.rs:1182 stopped driverの期限が過去になり50ms永久起床 / 対応: T5 round1でstoppedはtimer無しNotify待機、start/stop/最後のDropで両driverを起こす。paused 60秒でclock呼出し0を試験。

T5 round2: /root/request_raw_taskcheck CHECK ok / FINDINGS0。rootの再検証保持/stop中Notify待機/手動maintenance permitを規則全体として再点検。extension-host全141tests、failed0/ignored0、workspace clippy/default check成功。negative-root-retry.txt、negative-stopped-idle.txtで各fix-only revert失敗、runtimeをsha256=429d4964e2a8c5b35be48a3b1f33c80a92b5ab7807390d80ab7062169fe16c57へ厳密復旧。初回poll開始順序もfix-only revertで試行1成功/試行2失敗（negative-initial-poll.txt）、復旧・再build後上限32実子試験成功。

- [should][conv:-] controller/runtime.rs:244 child completeと別のworker完了を確認する公開口がない / 対応: cross round1でController::resourcesへIO/request使用中枠・実子・管理/poll busy・write ticketの診断sampleを公開。原子的/永続的な静止証明ではないと明記し、停止後の実gate worker保持を公開APIから試験。

cross round2: /root/request_raw_taskcheck CHECK ok / FINDINGS0。新public ResourceUsageと内部pool/ticket所有の接続を再点検。t7-cross-resource-testsとworkspace clippy成功。T1–T6を跨ぐ点検を完了し、test工程へ進む。

## ラウンド1（独立最終review）
- [must][conv:-] controller/runtime.rs:936 / :1304 実子枠の解放がdirtyを立てず、32起動+1OverLimitの1正常終了後も31running/1OverLimit/1Exitedで停滞する / 対応: codingへ差戻し。正常Exitedを維持した空枠再評価と実子回帰をT8として追加する。reviewer /root/controller_final_review、限定reproは/tmp/soda-final-review-0eswr1fx/src/main.rs、rawを現workへ保存。

T8 taskcheck round1: /root/request_raw_taskcheck CHECK ok / FINDINGS0。finished→dirty/Notify→maintenance→start_oneのExited保護/他登録起動を点検。runtime18testsとclippy成功、negative-capacity-reclaim.txtでfixのみrevert時31対32失敗、厳密復旧して同じ実子gate回帰pass。最終review round1の修正をlocal commitし、全体testと同じ不変条件の独立再reviewへ進む。

## ラウンド2（独立再review）
/root/controller_final_review CHECK ok / FINDINGS0。c22fee4の修正差分と、admission/closing回収→finished→dirty→maintenance→start_oneのExited維持/OverLimit再評価という不変条件全体を再点検。206tests/0failed/0ignored、fmt/clippy/default/release、修正版c22fee4の外部12smoke成功。最終reviewの通算はmust1（修正済）、should0/nit0。T7の検証/独立点検を完了しlocal deliverへ進む。
