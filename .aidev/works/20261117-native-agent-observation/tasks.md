# 親計画: owned担当観測

## 実装方針 / 分割判定
正典は同directoryのrequirements全12AC、designのcurrent API/数値予算/所有・失効、architectureのコンポーネントとtyped経路、research A1–A6。全体数十file、coreだけではcurrent認証、runtimeだけでは利用者操作を受入できない高結合機能のため、01-core→02-runtime→03-uiの単層subtaskとする。独立deliverできる振舞不変refactorを別途先行しない。親は統合test/review/deliverを担う。

## 順序 / リスク / 検証方針
rootが一次照合と実装を行う。01はowned OS+判定schema、02はactual run/caller/lease/HTTP、03はcurrent publication/dialog/恒久smoke。各子はtasks/coding/test/review、親へ戻って全結線を受入。重要な状態/IO/権限/protocolにtaskcheck、docs/見た目/tests-onlyはcross。全子/familyのcrossとfresh final、修正再点検を省かない。実変異→build→named failure→exact復元、変異中の別編集無し。taskごとlocal commit、途中push/PR無し。原repo/固定参照/実state/account/稼働PTYは不変更。private fixture、別committed target smoke、関連回帰を使う。他OS/正式性能/上位残機能を完了扱いにしない。

## タスク
- [x] T1: owned OS/finite screen/DTO/担当coreを子reviewまで完成する
  点検: 安全/状態/IO/protocol。子の重要taskをtaskcheck、子cross/fresh final、親全体review。
  対象: research A1,A2,A3、architecture OS/core、01-core、crates/pty/src/linux/observation（新）、crates/agent-observation（新）、Cargo.toml/lock
  依存: なし
  AC: AC1, AC2, AC3, AC4, AC5, AC7
  検証: owned実PTY/前面/世代/exec/wrapper/不完全、有限snapshot/分類正負/strict schema/Tracker。actual認証/HTTP/DOMは後続へ残す。
- [x] T2: actual caller/run/観測owner/HTTPを子reviewまで完成する
  点検: 認証/状態/実所有/protocol。子の重要taskをtaskcheck、子cross/fresh final、親全体review。
  対象: research A3,A4、architecture owner/Hub/HTTP、02-runtime、runtime/panes/owner/observation.rs、runtime/agents.rs、runtime/http/agents.rs（新）、Shared/cleanup
  依存: T1
  AC: AC1, AC2, AC3, AC4, AC5, AC7
  検証: actual grant/別caller/runtime/current pane/run/stop、worker遅延/取消/fault/lease/finite IO、HTTP schema/media/固定error/秘密非公開。served Vueは後続へ残す。
- [x] T3: current Vue/DOM/恒久smokeを子reviewまで完成する
  点検: client async/current protocolとdialog入力境界は子taskcheck、見た目/docs/test-onlyはcross。子fresh final/親reviewを省かない。
  対象: research A5,A6、architecture Vue、03-ui、web/src/agent-observation.ts/agent-client.ts/components/AgentObservation.vue（新）、App/client、tests/scripts/docs
  依存: T2
  AC: AC1, AC3, AC4, AC5, AC6, AC7, AC-I1, AC-I2, AC-I3, AC-I4, AC-I5
  検証: strict actual API/相関/current one promise、served dialog/明示更新/TTL/late/pane/run/切断/IME/focus/PTY漏れ、関連端末回帰。
- [ ] T4: 親全結線/独立review/local deliverを行い後続へ進む
  点検: 自前product差分の無い統合検証は単独taskcheckへ数えずfamily cross/fresh finalで点検。
  対象: 全12AC、actual process→PTY→API→served DOM、独立target恒久smoke、docs/migration/progress.md/上位tasks
  依存: T1, T2, T3
  AC: AC1, AC2, AC3, AC4, AC5, AC6, AC7, AC-I1, AC-I2, AC-I3, AC-I4, AC-I5
  検証: 親coding無し、統合test/review/deliverで消化。strict verify/coverage/local履歴。T7/T8全体/他OS/正式性能を未完了として残し次workへ進む。
