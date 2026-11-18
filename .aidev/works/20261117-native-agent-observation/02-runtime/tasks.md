# 子計画: actual runtime / owned observation / HTTP

## scope / 方針 / 依存
親requirements/design/architectureと親T2を継承し再決定しない。01-core review済みのProbe/Tracker/strict DTOをactual認証/Source/Hub/run/owner/HTTPへ接続する。frontend/CLI/TUI/desktop/operator/入力許可/実hookはscope外。Rootが一次照合/実装、重要3taskはtaskcheck、docs/tests/smoke-onlyはcross、最後にfresh finalと修正再点検。private HOME/PATH/cwd/PJ/state/port/専用プロセスのみ、task local commit/途中push無し。

## アンカー補足（Root一次確認）
- `runtime/caller.rs::CallerGrant`はactual AuthService/Clients/sessionを保持するreadonly capability。target serviceとのruntime pointer一致は未提供なので狭い照合helperを追加する。接続/input grantは作らない。
- `panes/source.rs::{workspace_version,with_current,with_version}`はcurrent document/explicit PJ epoch、`domain/model.rs::PaneContent`はterminal/appを区別。instance_versionはapp instance用なのでpane epochに流用しない。pane/runの実活性はHub Slot/ownerが照合する。
- `persist/operation.rs::OperationPool`は最大2、try acquire、blocking catch-unwind、取消/期限とは別のphysical settlementを持つ。StateFiles強参照とadmission leaseをactual closureへ渡す。global2 admission＋1/pane、追加queue無し。
- `panes/{mod,hub,owner}.rs`の既存Hub queue32/owner Control32は共用。Hubはobservation IOをawaitせず専用typed Job/replyをownerへ渡す。ownerは観測中もPTY/stopを処理する。
- `runtime/{mod,http,transport}.rs`と`http/work.rs`はmandatoryサービス/厳密HTTP/固定error wrapper/最後のcleanup経路。既存work/files→panes→authの終了とnamespace leaseを維持する。

## タスク
- [x] T1: actual caller/Source bindingと有限admission/physical IO resourcesを実装する
  点検: 認証/current状態/lease/IOのためtaskcheck。
  対象: 親research A3,A4、architecture typed binding/owned worker、runtime/agents{.rs,/binding.rs,/resources.rs,/tests.rs}（新）、runtime/caller.rs、runtime/mod.rsのmodule宣言
  依存: なし
  AC: AC1, AC2, AC4, AC5, AC7
  検証: actual login/失効/別caller/runtime、Source membership/explicit PJ epoch/terminal種別、finite2 admission/no extra queue/stop、取消・故障・遅延でもphysical settlement/StateFiles leaseを保持。run活性はT2、公開routeはT3まで未公開。
- [x] T2: Hub/PTY ownerのcurrent観測と実settlementを接続する
  点検: authoritative run/状態/worker/停止/actual所有のためtaskcheck。
  対象: 親research A3、architecture owner/Hub、runtime/panes/{mod,hub,owner}.rs、owner/observation.rs/hub/agent_jobs.rs（新）、T1 resources/binding
  依存: T1
  AC: AC1, AC2, AC3, AC4, AC5, AC7
  検証: actual Slot/run/owned Probeからcurrent担当/画面、別run/pane/PJ/delete/exec/foreground/input/output/resize/sync/late採用拒否、Tracker失効、worker中のPTY応答、observer abort/owner fault/stop/drain/lease。HubをIOで塞がず仮のack/ready/不在grantを作らない。
- [x] T3: strict HTTP/Shared/start-stopと恒久runtime smokeを実装する
  点検: 公開protocol/実接続/安全/終了のためtaskcheck。
  対象: 親research A4,A6、architecture HTTP/Shared、runtime/http/agents.rsとtests（新）、runtime/{mod,http,transport}.rs、scripts/smoke、scripts/smoke_agent_observation_runtime.py（新）、.aidev/config.yml、docs/agent-observation.md
  依存: T1, T2
  AC: AC1, AC2, AC3, AC4, AC5, AC7
  検証: actual private server/認証Cookie/namespace/method/media/body/duplicate/schema/response上限/固定error/秘匿、実pane start/observe/stop/restart/current性、shutdown時のaccepted worker drain、related regression。Coreだけのendpoint placeholderを公開しない。
- [ ] T4: runtime回帰/正式外部smoke/独立reviewを終えUIへ進む
  点検: docs/tests-onlyはcrossへ。product修正は該当重要taskへ戻して再点検、fresh final必須。
  対象: 全runtime slice、02-runtime test-result/review、committed外部worktree/独立target、親進捗/未結合一覧
  依存: T1, T2, T3
  AC: AC1, AC2, AC3, AC4, AC5, AC7
  検証: 実guard変異→build→指定FAILED→exact復元、適切なscoped回帰、cross。正式committed smokeはtest、fresh finalとこのtask checkはreviewで消化する（decisions D1）。coding承認時未check。actual DOM/操作は03-ui/親へ残し、子review後自動前進。
