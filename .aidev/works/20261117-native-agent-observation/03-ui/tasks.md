# 子計画: current Vue / dialog / actual served interaction

## scope / 方針
親requirements/design/architectureと親T3を継承し再決定しない。01-core/02-runtime review済みのcurrent APIへVueを直接接続する。Node互換reader・handoff・旧alias無し。readonly担当情報だけで、control/ready/実hook/入力許可/会話等は範囲外。Rootが一次照合と実装、重要3taskをtaskcheck、見た目/docs/tests-onlyはcross、fresh final/修正再点検を省かない。各task local commit、途中push/PR無し。

## アンカー / 順序 / 注意
- research A5/A6、architecture Vue/clientと親design「Vue / 操作」を正典とする。
- `web/src/client.ts::{phaseTo,clear,publish,workGeneration,workInspect,workRead}` は実connection epoch/current HTTPの既存入口。`work-client.ts`はone actual promise/latest/current/cancel/TTLの参照で、agent自身のbounded型と責務で実装する。
- `web/src/App.vue`のClient hooks `phase/state/status`、`selected/current/statuses`、`managementOpen`、`input/selectPane`、WorkInspection同期を参照。実通知時点で世代/対象を失効し、VueのcoalesceだけでABAを見逃さない。別pane/run/停止/切断/logout/hiddenはcloseし、late結果で再open/focusしない。
- `components/WorkInspection.vue`のnative dialog/初期heading focus/Tab/cancel/IME/イベント境界と`WorkspaceFiles.vue`は既存参照。現在target/run無しも理由を表示でき、absenceやreadyを捏造しない。受信で端末/表示paneを作り直さない。
- 02-runtime permanent smokeは backend まで。実Vue bundleをbuild→release serverのembed build完了→actual served DOMを検証しasset一致を確認する。private HOME/cwd/PATH/CLI/state/port/browser profileだけを使う。

## タスク
- [x] T1: strict snapshot型とcurrent HTTP transportを実装する
  点検: 公開protocol/相関/current/秘匿のためtaskcheck。
  対象: research A5、02-runtime strict DTO/HTTP、web/src/agent-observation.ts（新）、web/src/client.tsのHTTP/epoch、tests/agent-observation.test.ts・agent-transport.test.ts（新）
  依存: なし
  AC: AC1, AC3, AC5, AC6, AC7
  検証: version1/3canonical nonnil distinct UUID/enum/state-evidence/status-agent/5秒safe time/byte上限/unknown duplicate fields/相関、actual Cookie/no-store/current epoch/cancelと固定error。metadataをinput grantやreadyへ変換しない。
- [ ] T2: one actual promiseとcurrent publication/expiryのownerを実装する
  点検: 非同期状態/保持/失効と有限IOのためtaskcheck。
  対象: research A5/親architecture owner、web/src/agent-client.ts（新）、web/src/work-client.tsの参照、tests/agent-client.test.ts（新）
  依存: T1
  AC: AC1, AC4, AC5, AC6, AC7, AC-I1, AC-I2, AC-I4
  検証: explicit open/refreshのみ、1actual promise＋latest intent1、cancel/late/close/context/pane/run/PJ/phase/epoch/hidden/dispose、期限timerは失効だけ、unknown/staleへ前値を混ぜない。promise実settlement前にslotを返さず、UI intentから観測権限を捏造しない。
- [ ] T3: native dialogとAppの実入力・対象・focus境界を接続する
  点検: current publication/実操作/PTY境界のためtaskcheck。
  対象: research A5/親design Vue操作、web/src/components/AgentObservation.vue（新）、web/src/App.vue、必要な既存style、testsのdialog/current/focus/browser harness
  依存: T1, T2
  AC: AC1, AC3, AC4, AC5, AC6, AC7, AC-I1, AC-I2, AC-I3, AC-I4, AC-I5
  検証: current terminal paneから開く/非稼働理由/推定・根拠・確認時点・期限/更新・close、native Enter/Space/Tab/Escape/IME、copy/plaintext/keyboard-paste-wheel PTY遮断、消失openerのfallback、受信時focus不変、selection/stop/logout/disconnect/modal排他、TerminalPane非再生成。server実IO停止とUIの表示失効を区別する。
- [ ] T4: actual served DOM/恒久smoke/回帰/外部正式testとreviewを終える
  点検: docs/tests/smoke-onlyはcross。product修正は重要taskへ戻して再点検する。
  対象: research A6、private browser harness、web/tests/agent-observation*.spec.tsと専用Playwright設定（新）、scripts/smoke・必要なprivate server fixture、.aidev/config.yml、docs/agent-observation.md、03-ui test-result/review/committed外部target
  依存: T1, T2, T3
  AC: AC1, AC3, AC4, AC5, AC6, AC7, AC-I1, AC-I2, AC-I3, AC-I4, AC-I5
  検証: actual API→served Vue・native dialog、late/focus/IME/clipboard/PTY受信記録/terminal identity、適切な関連端末/既存modal回帰、実guard変異→build→namedFAILED→exact復元。外部committed buildとasset同一性、cross/fresh final、strict verify。正式外部testはtest、fresh final/このtask checkはreviewで消化しcoding承認時は未check（D1）。親全12AC全結線と全移行台帳は親へ引き継ぐ。
