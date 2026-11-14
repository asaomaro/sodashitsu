# タスク: Linux process spawn所有

## 実装方針
既存private Linux module内のstd child所有/登録/回収を共同で修正し、登録失敗の実子/負対照を先に点検。次に既存Node/native回帰と文書/台帳を同期し、外部14smoke/最終reviewへ進む。小規模の不可分修正なのでsubtask層は使わず通常task単位local commit。root直列、一次照合root、独立点検のみ委譲。

## 作業順序と依存関係
下の依存に従う。既存2s grace/3s cleanup/200ms drainと公開契約は固定し、別workのPTY deadlineへ同一化しない。

## リスク / 留意点
Guard前の失敗窓/部分pipe登録/Childに残るFD/Dropとreaper/最終signal前reap/ownership lost/EOF誤判定/期限の混同。負対照が漏らすfixtureは捕捉PIDのWNOWAIT確認後だけcleanupし、他PIDへ操作しない。原典/registry照合はroot。

## テスト方針
private登録callbackで3段階のErrを実子へ注入、PID回収/FDを確認。Guard birthを登録後へ戻すfix-only負対照は再build→runtime失敗→fixture cleanup→exact復旧→positive。既存process/launch/flow/input/request/controllerとNode/native release往復を保持。T1は安全/状態のtaskcheck、T2 test/doc中心はcross/finalへ。実装修正が必要ならT1の全不変条件を再点検。全体fmt/clippy/tests/default/release1回、外部committed14smoke、fresh最終reviewと必要修正再review。

## タスク
- [x] T1: std child所有・pipe登録・回収の窓を修正する
      対象: crates/extension-host/src/process/linux.rsのobserved_exit/GroupGuard/OwnedChild/spawn/run/reap_before/private registrar/unit、必要ならprocess/io.rsの内部deadline観測のみ。research A1/A2
      依存: なし
      AC: AC1, AC2, AC3, AC4
      点検: taskcheck（全所有/Err/Drop/FD/EOF/期限）、登録失敗3stage/修正前配置の負対照と安全cleanup、scoped tests、local commit
- [ ] T2: 既存回帰・root監査と仕様/台帳同期
      対象: crates/extension-host/tests/process.rsの必要追加回帰、docs/compat.md、docs/migration/progress.md、親tasksT4、現work evidence/test-result/review、workspace checks。research A3/A4
      依存: T1
      AC: AC1, AC2, AC3, AC4
      点検: test/doc/既存checksのみcross/final、root archive/公開shape/lock/source不変を照合。もし製品修正ならT1へ戻す。local commit
- [ ] T3: 外部14smoke/最終review/local着地（test/review工程で消化）
      対象: 現work test-result/review/metrics/state、外部committed worktree
      依存: T2
      AC: AC1, AC2, AC3, AC4
      点検: 自前製品差分無し、fresh最終review/修正再review、local履歴を保持して次未完了taskへ継続、途中push無し
