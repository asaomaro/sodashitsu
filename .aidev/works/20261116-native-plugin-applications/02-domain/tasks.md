# 子計画: current app domain / owned persistence / Source

## 凍結scope / 順序
親02-domainのscopeをT1〜T6へ直列分解する。再分割せず、current schema一つへ変更する。root実装/一次照合、状態・保存・protocolを触るT1〜T6すべて重要taskcheck、各task local commit、全cross/fresh final/修正再review。公開app admission/routerは03、SDK/CLI新操作は04、完成AppClient/selector/表示は05。T7は正式test/reviewで消化する確認task。

T1では現在型とRust既存consumer/fixtureを機械的追従し、terminal launchへは明示variant検査を置く。T4でslots/回収/全pane予算まで実Hubを完成する。途中にappへ偽shellを与えない。T6はVueの現在DTOとbaseline操作だけを追従し、未提供appを端末停止表示で隠さない。

## 検証方針
pure roundtrip/unknown/missing/ID/予算/plan・anchor再配置、actual owned保存replacement/cleanup/caller drop、実Hub terminalだけの所有/起動/回収、同じlock内Doc/revisionとcurrent Registry/project metadataを確認する。新規利用current shapeだけで全fixtureを更新、old parser/aliasを追加しない。重要single-policy negativeは指定FAILED/実rebuild/exact SHA復元、他edit/build/reviewを並行しない。scoped suiteとcommitted外部smoke、最後の独立review。全API/SDK/Vueは親へ残し、全22smokeの二重実行をしない。

## タスク
- [ ] T1: current content/project/viewのstrict domain型とRust既存consumerを更新する
  対象: research A1/A2/A10、domain/src/{model,validate,operations}.rs・tests/{session,operations}.rs・examples/session_smoke.rs、server/runtime/panes/{mod,hub,source}.rsとdisplays/mod.rs、Rust current fixture/constructor
  依存: なし
  AC: AC1, AC2, AC3, AC6, AC7
  検証: required nullable project_dir/required views、TerminalとAppの排他的content、main binding UUID/key、view UUID/key/view_id/target/real anchor/7placement、8/tab・64全view・64全pane、重複/nil/不正型/予算・旧shape拒否/current roundtrip/UUID保持。Rust workspace全target checkで機械的consumer漏れを検査。T1ではapp PTY拒否を明示しdummyを作らない。
- [ ] T2: app/view/projectの純粋計画とanchor閉鎖を実装する
  対象: research A1/A2、domain/src/operations.rs::{Edit,EditOutcome,SessionDocument::plan,remove_tab,remove_leaf}とtests/operations.rs/new apps.rs
  依存: T1
  AC: AC1, AC2, AC5, AC6, AC7
  検証: app新tab/追加view/remove/move/set_project、UUID生成/保持、同tab実anchor、pane target閉鎖時削除/tab target生存paneへ再anchor、全数予算/拒否の非破壊性。planはpure値だけで認可しない。public endpointは03。
- [ ] T3: 通常domain保存のactual replacement/cleanup報告を所有する
  対象: research A2/F3、server/runtime/storage.rs::{settle,StateFiles::work,replace,save_domain}、persist/atomic.rs::PreparedWriteの実reportと関連storage試験
  依存: T2
  AC: AC2, AC5, AC6, AC7
  検証: actual replacementとcleanup failure/timeout/取消を未実行へ丸めず有界owned IOで完了回収。保存前expected比較/lease保持/current通常readを維持。Auth保存等の別契約を不必要に変えず、初回移行/コンバーター無し。
- [ ] T4: Hubをterminal所有と全domain変更の実効果へ接続する
  対象: research A2/F2/F3、server/runtime/panes/{hub,topology,mod,snapshot}.rs、server/tests/topology.rsとHub unit test
  依存: T3
  AC: AC2, AC3, AC5, AC6, AC7, AC-I5
  検証: slots/spawn/start/観測/input/resizeはterminalのみ、appだけの通常restoreでPTY/slot無し、app/pane/tab閉鎖の回収と無shell、64総pane制限をslotsで代用しない。保存済cleanup問題でもactual documentを同期公開し、公開不能はfault。caller取消後のaccepted Job保持、既存terminal失敗rollbackを維持。
- [ ] T5: Sourceのcoherent revision/project/content/view metadataを公開する
  対象: research A2/F4/F5、server/runtime/panes/source.rs::{Inner,current,with_current,publish,scope_snapshot}、displays/mod.rs::workspaceと関連Source/Registry試験
  依存: T4
  AC: AC1, AC2, AC5, AC6, AC7
  検証: Doc+revisionは同RW lock、initial1/checked increment/u53内、Registry→Doc→notify順とpublishing fence保持、project_dirをFolder明示projectへ反映、actual ext.panesへcontent/instances/current metadataを公開、旧watch/同値別Arc/revision枯渇の拒否。既存display actual grant/lock順を壊さない。
- [ ] T6: Vue/CLIと既存fixtureを現在DTOへ揃える
  対象: research A9/A10、web/src/{protocol,client,App,workspace}.ts/Vue、components/{PaneView,PaneLayout}.vue、web/tests/{fixtures,harness,browser,display-browser}、server/tests/current fixtures、sodactl既存document consumer
  依存: T5
  AC: AC2, AC3, AC6, AC7, AC-I5
  検証: strict current content/project/views parserとterminal visible filtering、app未提供を明示しTerminalPaneをmountしない、display anchorはreal pane維持、既存操作/狭幅/PTY所有/current fixturesの追従。新selectorやapp APIは03/05。型check/build/関連DOM/browserでbaselineを確認。
- [ ] T7: 正式単独検証と独立review後に03へ引き継ぐ
  対象: T1〜T6/test-result/review/walkthrough/committed外部scoped smokeと親進捗
  依存: T1, T2, T3, T4, T5, T6
  AC: AC1, AC2, AC3, AC5, AC6, AC7, AC-I5
  検証: test/reviewで消化。重要taskcheck/cross/fresh final/修正再review、negative/exact復元、strict verify。実catalog/run admission/semantic API/SDK/servedGUI全結合は後続と親の未検証穴へ明記。子review後03へ自動前進、途中push無し。
