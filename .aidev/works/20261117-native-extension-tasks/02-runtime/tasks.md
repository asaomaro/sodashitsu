# タスク: actual extension task runtime／Hub保存・起動

## 実装方針
親design/architectureの02-runtime scopeに固定する。01-core review済みをproducerとして、current instance所有と有限record→非起動でPTY資源を用意するowner→typed Hubの保存・activation→actual provider起動停止の順に結ぶ。root実装と一次source照合、重要taskcheck、cross/fresh finalと修正再review、各task local commit。子deliver/途中push無し。両SDK/UI/全作者結合は03/親へ残す。

## 作業順序と依存関係
下の依存に従う。公開featuresはproviderが実結線されるT4まで増やさない。pure値/単独Controller成功を実保存・process成功と混同しない。source/artifact私有名の一般化は同じ所有世代mapを使うためで、別の互換経路は作らない。

## リスク / 留意点
実Secret/GUI grantを捏造しない。actual extension Authorityを持つtyped Hub jobを通常authenticated jobと分ける。通常topologyのlaunch-before-saveを流用しない。未起動paneを先に保存・公開、再認可とcancel/deadline確認後にactivation commit、actual closureにInitialLaunch directory leaseもmoveする。guard内IO/await/reentrant publish/最後のpayload drop禁止。caller Dropで受理済み仕事を消さず、shutdownはactual IO/保存/spawn/reapを所有する。既に生成したpaneを失敗/取消で勝手に削除しない。snapshot/argvを永続化/診断へ出さない。

## テスト方針
actual Controller/RunContext/AgentStart/main・view/明示project/Source世代をprivate source fixtureで検証。根拠なしにRunContextやConnectionGrantを生成しない。失効とA→B→A、重複prepare/start/status、unknown ID/expiry/no replay、finite IO/record/Hub queue、保存effect/cleanup/公開失敗、caller取消、spawn失敗、actual native PTY cwd/argv、通常Start/restart、StateFiles leaseとshutdownをbarrierで観測する。5kindはprivate PATH/HOMEのfixture実行体だけ、real model/実state/実server/元repo/固定参照は不変更。

各重要taskの保護に一箇所変異→actual rebuild→named FAILED→exact restore、変異中の他edit/build/review無し。全suiteの意味のない重複実行を避け、shared sourceを変更したときだけ関連全体を再検証する。独立committed worktree/targetで恒久既存server/関連scoped smoke。actual SDK/served Vue/利用者操作は03/親の未結合穴へ引き継ぐ。

## タスク
- [x] T1: current instance guardと有限task record／prepare／status／cancelを実装する
  対象: research A3,A4,A5、architecture Broker/Target/records、server/runtime/tasks（新規）、apps/targets.rs、panes/source.rs／source/artifacts.rs、runtime/mod.rs／extensions Host constructor・lifecycle／ScreenPorts prepare producer dispatch、Cargo workspaceとserver依存
  依存: なし
  AC: AC1, AC2, AC3, AC4, AC5, AC7
  検証: actual Authorityとmain/view/key/project、Source同read/ownership ABA、prepare duplicate/別kind競合、ready/unknown/期限/cancel/stop、64global/8runとCore IO lifetime。artifactのprivate名称変更は既存関連回帰を通す。実Hub起動/外向けfeaturesは後続。taskcheck対象。
- [x] T2: 非起動のPTY準備とactual launch closureのdirectory所有を実装する
  対象: research A3/F10,F12、architecture PreparedStart、panes/owner.rsと関連private tests、Core InitialLaunch consumer
  依存: なし
  AC: AC2, AC3, AC5, AC7
  検証: prepared resourcesはchild無し、permit/terminal reclaim、directory FDのactual spawn closureへのmove、actual nativePTYのcwd/argv、normal ownerの同じExitObserver/StateFiles leaseとcancel/shutdown回帰。new unsafe/pre_exec変更無し。taskcheck対象。
- [ ] T3: typed Hubの未起動保存とcurrent activation commitを実装する
  対象: research A2,A3、architecture TaskJob/Hub/Slot、panes/mod.rs／hub.rs／tasks.rs（新規）、runtime/tasksとdomain::TaskPane
  依存: T1, T2
  AC: AC1, AC3, AC4, AC5, AC7, AC-I2, AC-I4
  検証: 同じ32queueのtyped job/実Session auth維持、background focus、save/publication後の未起動slot、保存effect/cleanup/unknown、遅い保存中のcancel/失効とcurrent再検査、commit前の非起動とcommit後のowned actual結果、生成pane保持、重複start/期限/queuefull/no replay、通常Startのshell、shutdown/reap。taskcheck対象。
- [ ] T4: actual extension providerとserver起動停止へ結線しfeatureを告知する
  対象: research A3,A5、architecture ScreenPorts/Host/lifecycle、extensions.rs／extensions/control.rs、runtime/mod.rs／transport.rs、actual fixture tests
  依存: T1, T2, T3
  AC: AC1, AC2, AC3, AC4, AC5, AC7, AC-I2, AC-I4
  検証: actual producerで5methodsをAgentStartの現在許可とLinux実providerに限り告知、method自体の再認可、stopped/Clients停止/IO join/Hub drain順、HTTP/WSのfake grant無し、既存artifact/app/PTY/server auth回帰、外部committed scoped smoke。両SDK/実Vueは03/親へ残す。taskcheck対象。
