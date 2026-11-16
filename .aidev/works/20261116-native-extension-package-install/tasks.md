# 親タスク: 導入管理と実起動検証

## split判定 / 実装方針
31–35製品file見込み、現在登録/準備IO/CLI/実起動の状態契約が高結合。01-installが提供するmanaged登録とartifactを02-runtimeが検証し、共同で初めて実利用できるため単層subtaskへ分ける。子の境界はここで凍結する。rootが直列実装、重要taskのtaskcheck/cross/最終reviewだけ独立context。各task local commit、途中push/PRなし。

## 子の境界 / 順序
- 01-install producer: PackageRef/Entry binding、PackageHeader、persistの準備file/有界一覧、同Context ConfigEditStore、package install/list/verify core、install/list CLIと必要DTO/asset。未検証managedのhost既定拒否も提供する。enable/disable/removeのCLI/実server resolverは提供しない。見込18–22files、各taskはより小さく切る。
- 02-runtime consumer: producerのverify coreを使うenable/disable/removeとCLI、実server resolver設定、scope/承認/失効/起動経路の結線とscoped検証。producer契約変更が必要なら親designへ戻す。見込12–16files。
- 親: Rust/Node実配布物を導入して実画面grant/実serverで動作、再起動/改変拒否、served Vue、committed外部全smoke、全ACとfresh final。子単独testが結合受入を代弁しない。

## リスク / 留意点
旧台帳/reader/互換性/初回移行なし。準備artifact残存と登録effectを別々に記録し、結果不明の登録先codeを消さない。disableはbroken payloadでも可能、removeはdataを保持。単一Contextのcommit一回、実IO完了までのowner/slotを維持する。負対照中は他edit/build/reviewを重ねない。

## テスト方針
子はunit/契約とprivate実IO/CLIまで。01はheader/strict ref/binding/通常Entry、未提供verifier拒否、safe準備/有界走査/競合/取消/cleanup/CAS、一覧無副作用。02はfull検証の起動接点/管理操作/破損停止/権限とscope。親は実Rust/Node/server/current grantとreconcile、assetを本当にserveしたVue、外部committed smokeを行う。重要taskは子tasksで明示、文書/testのみはcross、fresh finalは省略しない。正式他OS/性能は本workで未検証。

## メタタスク
- [ ] T1: 01-installの導入producerを子reviewまで完了する
  対象: research A1–A5/A7/A8、architecture「コンポーネント」、01-install
  依存: なし
  AC: AC1, AC2, AC4, AC5, AC6, AC7
  検証: 子unit/実IO/CLI・重要taskcheck/cross/fresh review。実server起動は未完了のまま親へ渡す。
- [ ] T2: 02-runtimeの管理と実検証consumerを子reviewまで完了する
  対象: research A5–A7、architecture「処理フロー」、02-runtime
  依存: T1
  AC: AC3, AC4, AC5, AC6, AC7
  検証: 子の管理/実resolver契約、重要taskcheck/cross/fresh review。
- [ ] T3: 親結合test/fresh final/文書/受入・着地を完了する
  対象: 子test-result未結合、requirements AC1–AC8、scripts/smoke、docs/extension-packages.md、親test-result/review/native進捗
  依存: T1, T2
  AC: AC1, AC2, AC3, AC4, AC5, AC6, AC7, AC8
  検証: 親test/review/deliverで消化する（親codingは作らない）。committed外部smoke、実Rust/Node/server/current grant/served Vue、全AC、新規context全体review、strict verify、local deliver、残サービスへ継続。
