# 子計画: current Vue app / views / operations

## 凍結scope / 順序
親05境界内でT1→T2→T3→T4→T5→T6→T7→T8を直列実装する。main app/追加view、selector/project/公開操作と結果、現在の既存資源/focus所有をconsumeする。自由D&D/resize/TUI/desktop/新backend providerは作らない。root実装/一次照合、重要T1〜T6を独立taskcheck、T7テスト/文書はcrossへ、全cross/fresh final/修正再review、各task local commit。T8はtest/reviewで消化し自前product差分無し。

## 検証方針
現在DTO/UUID/予算/opaque schema/result_jsonを確認し、AppClientの1実read/2秒・visibility/epoch/cancel/本文回収と32枠accepted owner/累計30回×2秒/read-only/no replayを単独確認。既存DisplayClient/FrameHost/DisplayFocusのactual ownerを共有し、選択したcurrent run/anchor/nameだけを一mount、未選択はattach/fetch/readyしない。7固定配置と狭幅・native dialogの名前/確認/取消/Tab/Enter/Space/Escape/世代focusを実DOMで観測する。SFC fake transportは表示契約と明示し、real grant/SDK author全結合を親へ残す。E2Eと回帰negativeはAGENTS索引条項を読み、指定FAILED/実build/exact source・必要dist復元、negative中の他edit/build/review無し。元repo/固定参照/実server/state/credentials不変更、private fixture/portのみ。

## タスク
- [x] T1: current app DTO/有限JSONと実Clientの認証API consumerを追加する
  対象: research A9/A10、web/src/new apps.ts、client.ts::{http,displayRead,displayMutate,displayGeneration}、protocol.ts/既存display-frame/protocol.tsの現在JSON、new tests/apps.test.ts・client app tests、03 runtime/http/apps.rs・apps/catalog.rsの出力参照
  依存: なし
  AC: AC1, AC2, AC3, AC4, AC5, AC6, AC7, AC-I2
  検証: exact current catalog/選択参照/instances/main/views/構成7variant/結果domainとknownUUID、limitsとu64のraw JSON文字列保持、unknown/duplicate/nil拒否。実same-session Connection-ID・client epoch・read-only POST区別・取消/本文budget/一mutationをconsumeし偽grant無し。public schema/paramsをevalしない。
- [x] T2: visible catalogを所有するAppClientを実装する
  対象: new web/src/app-client.ts・tests/app-client.test.ts、DisplayClientのview/reset/disposeとClient現在API
  依存: T1
  AC: AC1, AC2, AC3, AC5, AC6, AC7, AC-I2, AC-I4
  検証: 1実read/2秒、visible appまたはselector時だけ、workspace/epoch/可視性/取消/late結果/current Source変化に追従。単一coherent catalog、有限候補/instance・current run/declの非推測、非表示idle timer無し・reset/disposeの実body回収。Entry shadow/persistent app台帳を作らない。
- [ ] T3: dialog外のaccepted構成/公開操作ownerを実装する
  対象: new web/src/app-operations.ts・tests/app-operations.test.ts、display-operations.tsの現有界owner参照、Client current app API
  依存: T2
  AC: AC2, AC4, AC5, AC6, AC7, AC-I2, AC-I4
  検証: knownUUID/immutable intent/domain/caller epoch、最大32記録、累計30read×2秒/以後manual、切断/閉dialog/timeoutでもno mutation replay、known readのみ。別sessionの過去本文を次のloginへ見せず、sent効果/不明をnoneと偽らない。回収と停止/late callbackを確認。
- [ ] T4: current main/追加viewの単独rendererと7固定配置を追加する
  対象: new web/src/app-views.ts、components/new AppPrimary.vue/AppViewHost.vue、components/{DisplayFrame,DisplaySurface,PaneView}.vueの現在資源契約、style.css、new tests/app-views.test.ts・apps-ui.spec.ts
  依存: T3
  AC: AC1, AC2, AC3, AC6, AC7, AC-I1, AC-I4, AC-I5
  検証: catalog current run＋実anchor＋完全表示名/mobile名/UUID32名・kind/format、inactive/未提供/禁止/停止理由、一mount・一般面との重複除外・未選択fetch/ready無し。既存FrameHost/DisplayFocusを共有しlate focusを拒否、7配置/狭幅/terminal最小/close到達をDOMで確認。binding閉鎖とdisplay dismissを混同しない。
- [ ] T5: アプリ/ビュー・project・公開操作の選択確認dialogを実装する
  対象: components/new AppManager.vue/AppOperationStatus.vue、AppClient/AppOperations、components/{ExtensionManager,RegistrationEditor,DisplaySettings}.vueのnative dialog規範、new apps-ui.spec.ts/fixture
  依存: T4
  AC: AC1, AC2, AC3, AC4, AC5, AC6, AC7, AC-I1, AC-I2, AC-I3, AC-I4, AC-I5
  検証: 名前付き入口→current候補/radio-target/配置/project/公開操作→明示確認cancel初期focus→一確定→結果→戻る。未送信Escape/取消は無変更、current版/epoch変化は再確認。Tab循環/Space/Enter/headingと生存opener復帰、late作成/返答が別選択を奪わず、key/wheel/pasteがPTYへ漏れない。schema/resultはtext、paramsはbounded exact JSON。
- [ ] T6: App/PaneLayoutへ現在選択・表示・閉鎖と資源所有を結線する
  対象: web/src/App.vue、components/{PaneView,PaneLayout,WorkspaceTabs}.vue、style.css、Client/DisplayClient/AppClient/AppOperationsのcomposition、既存browser.spec.ts/display-ui.spec.ts/new apps UI tests
  依存: T5
  AC: AC1, AC2, AC3, AC4, AC5, AC6, AC7, AC-I1, AC-I2, AC-I3, AC-I4, AC-I5
  検証: terminal visible setとdisplay anchor set分離、tab target/zoomで必要anchor保持、appにPTY mount/開始をしない。アプリ/ビュー入口・project/semantic/結果の実画面導線、現在bindingのpane/tab closeをguarded App APIへ、unsupported ordinary操作で迂回しない。状態更新/再接続/ログアウト/hidden/disposeの回収、既存IME/clipboard/keyboard/比率/zoom・display settings/通常面を保持。
- [ ] T7: 親のactual SDK/API/CLI/servedVue結合入口と恒久smokeを準備する
  対象: web/tests/new apps-integration.spec.ts・private fixture/helper、既存tests/fixturesとplaywright.config.ts、04 actual Rust/Node app例/CLI、scripts/smokeとnew app smoke helper、.aidev/config.yml、docs/{app-runtime,web}.md
  依存: T6
  AC: AC1, AC2, AC3, AC4, AC5, AC6, AC7, AC-I1, AC-I2, AC-I3, AC-I4, AC-I5
  検証: 実current Entry/Authority/session/grant/SDK/CLI/servedVueを通す親用fixtureと終了する恒久新app入口を用意する。fake成功/固定grantを使わず、child単独試験と親全結合の受入を区別。親でcreate/add/all配置/操作/u64/保存restart/失効/cleanup/無PTYを確認する入力・手順を揃える。文書/試験入口だけなのでtaskcheck件数に入れずcrossへ。
- [ ] T8: 単独正式検証と独立review後に親全結合へ引き継ぐ
  対象: T1〜T7/test-result/review/walkthrough、committed外部scoped smoke・親進捗
  依存: T1, T2, T3, T4, T5, T6, T7
  AC: AC1, AC2, AC3, AC4, AC5, AC6, AC7, AC-I1, AC-I2, AC-I3, AC-I4, AC-I5
  検証: test/reviewで消化。重要taskcheck/cross/fresh final/修正再review/negative/exact復元、既存全browserとcommitted単独外部起動確認/strict verify。子review後は親統合test/reviewへ自動前進し、恒久全smoke/actual SDK-authority/API/CLI/servedVueと全12ACを親で受入する。途中push無し、残native全移行へ継続。
