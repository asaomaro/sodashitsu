# 子タスク: current Vue / 表示面 / 設定 consumer

## 実装方針 / 順序
親design/architectureと04の凍結境界を継承し、rootがwire→transport→資源owner→static表示→script focus→設定→SDK例/手順/結合入口を直列実装する。再分割しない。各taskを独立点検/検証/local commitし途中push/PR無し。T8はtest/reviewの確認task（D1）。

## リスク / 留意点
- 02の現在metadataはepoch UUIDとpane/id/version UUID、owner run_id/extension_id/scope、kind/format/title/size/collapsed/expires_at_ms。extension wire camel/REST-meta snakeを混同しない。data_jsonだけを03のexact integer codecへ渡し、既存main/PTYのsafe integer検査を緩めない。
- subscription毎に新UUID。古いevent/frame/ACKを新subscriptionへ書き換えない。ordered WS内でbody/RPCをawaitせず、metadata反映/actual port handoff後にACKする。PTY既存global ACK/input/公平選択/resizeを保持する。
- raw body fetchは全体2、current target/phase/visible/世代が変わればabort/cancelして実reader回収。blank channel+本文取得→backend ready ACK→一render。作者実行完了をready/queuedと呼ばない。
- collapsed/unmountはframe閉鎖/port/bodyを回収し、開くとcurrent版を読み直す。dismiss/reportはknown IDで一度だけ送る。updateはfocusを奪わず、旧callbackでhead/dialog/PTYへ戻さない。
- staticは03修正どおりTab可、scriptは初期tab-1/overlayで明示gesture後だけengage。trusted Escapeはlive headへ、無断focusは元の生存要素へ戻し同pane60秒3回で閉鎖/5分cooldown。hidden/phase/版/blocked変更でlate focusを許可しない。hard CPU/heap/全navigation事前遮断は保証しない。
- settingsはcurrent version/value→checkbox→確認→確定。取消/Escape/通信対象変更は未確定intentを無効化。dialog closeはaccepted IO取消ではない。累計30×2秒read/後はmanual readだけ、再mutationなし。

## テスト方針
T1〜T7と追加修正T9はprotocol/state/所有/focus/公開入口を変更するのでtaskcheck、確認だけのT8はcrossへ。pure/mock transport/DOM部品は単独契約として明示し、actual server認可の固定成功をproductに置かない。03の配信固定pageを使う部品browser試験もnativeSDK/API全結合を代弁しない。重要保護は一箇所変異/現物rebuild/指定FAILED/raw/exact SHA復元、負対照中の並行edit/build/review無し。最後cross/fresh finalと修正差分再reviewを省かない。

親統合用の実SDK/served Vue E2Eと恒久display smokeを用意し、親が既存全browser/全smokeと共に実行して結合を受入する。子では変更に合うscoped単独試験とcommitted独立worktreeの起動確認を行い、全体testを理由なく二重に流さない。正式資源/他OSや残T7以降を完了扱いしない。

## タスク
- [x] T1: 現在display wire/DTOと厳密parserを定義する
  対象: 親research A7/architecture Vue-frame、02 runtime/displays/{view.rs,delivery.rs,journal.rs,settings.rs}、crates/display/src/{types.rs,model.rs}、web/src/protocol.ts helpers、new web/src/displays.ts・wire単独tests
  依存: なし
  AC: AC3, AC4, AC6, AC7, AC-I2
  検証: metadata/data/subscribe/frame/ACK/現在preferences/operationのexact shape/UUID/owner/format/byte・scalar・数・depth、malformed/未知/重複target/current結果の対応を検査。data_jsonを文字列で保持しbig integerをmain Numberへ変換しない。現在設定のuncertain+actual effect/error/cleanup/resultを取り落とさない。
- [x] T2: Clientの現在WS/HTTP display transportを接続する
  対象: research A5/A7、web/src/client.ts::{receive,clear,request,control,http}、web/src/protocol.ts Packet接点、new display transport tests、02 runtime/http/displays.rs・view_api.rs
  依存: T1
  AC: AC3, AC4, AC5, AC6, AC7, AC-I2
  検証: actual connection/epoch付きsubscribe/frame/即ACKとdisplay event接点、ordered receiveでHTTP/ready replyを待たない。raw body UTF8/2MiB/id-version-byte headers/実reader cancel/epoch拒否、同session実connection headerだけ、knownIDの一度mutation/結果readを公開し再送しない。既存PTY/input/controls/登録body上限を保つ。
- [x] T3: subscription/本文/現在frameと操作観測の有界ownerを実装する
  対象: research A7/03 Host契約、new web/src/display-client.ts・display-operations.tsと単独tests、T2 transport/Client Pending.apply同期reply接点（D5）
  依存: T1, T2
  AC: AC3, AC4, AC5, AC6, AC7, AC-I1, AC-I2, AC-I4
  検証: visible最大64/current subscription、有限面集合からのfetch全体2/取消実回収、stale response破棄、body+blank ready→backend ready ACK→一render、data actual handoff後ACK、版/phase/pane/close/collapseの回収。操作ID/intent固定/上限32/不明保持/read-only有限観測/手動read/close後所有と再送無し。実consumerが揃うまでscript能力を広告しない。
- [x] T4: 静的表示面を既存pane/terminalの隣へ接続する
  対象: research A7、web/src/{App.vue,style.css}・components/PaneView.vue/TerminalPane.vue、new components/{DisplaySurface.vue,DisplayFrame.vue}、03 FrameHost、new web/tests/display-ui.spec.ts（部品契約fixture）
  依存: T3
  AC: AC3, AC4, AC6, AC7, AC-I1, AC-I3, AC-I4, AC-I5
  検証: panel右/band上・題/拡張owner/scope/head、native disclosure aria-controls/expanded、dismiss、collapse回収/current再取得、狭幅stack/scroll。TerminalPaneのrun key/ref/IME/input/focus/resizeを保持。staticフォームTab/Enterを維持し、本文更新やlate callbackでfocusを奪わない。部品fixtureをactual server認可と称しない。
- [x] T5: scriptの明示engage/非steal/escape/cooldownを実装する
  対象: 親design focus規則、T4 components、new web/src/display-focus.tsとfocus単独/実DOM tests、03 Hostのvisibility/escape/close接点、static.tsのfocusin/window focus接点（D7）
  依存: T4
  AC: AC3, AC4, AC5, AC6, AC7, AC-I1, AC-I3, AC-I4, AC-I5
  検証: 初期overlay/tab-1→明示gestureのみengage、親の実DOM focus観測/元のlive要素へ復帰/同pane60秒3回→閉鎖5分cooldown、trusted Escape→現head、hidden/版/phase/blocked/旧callbackでfocus不変。現在consumer/標準reviver source対応が揃うときだけscript capabilityを登録。03のvisible ping/10秒期限/第二load/report回収へ接続する。
- [x] T6: 表示設定dialogとknown IDの完了観測を実装する
  対象: research A7、new components/DisplaySettings.vue・DisplayOperationStatus.vue、T4 DisplaySurfaceの共有結果表示接点（D8）、AppのmanagementOpen/focus世代、T3 display-operations.ts、既存RegistrationEditor.vueを現在UI規範の参照、単独state/DOM tests
  依存: T3, T5
  AC: AC3, AC4, AC5, AC6, AC7, AC-I2, AC-I3, AC-I4, AC-I5
  検証: header入口/厳密read/checkbox→current版確認→一確定、取消/Escape/通信対象変更で未確定を破棄。native dialog Tab内閉じ/初期focus/生存opener復帰/PTYへ入力漏れ無し。accepted結果は閉じても保持し累計30回×2秒readだけ、後は手動read、uncertain/effect/cleanupを正確表示しmutation自動再送なし。
- [x] T7: 現在SDK例/利用手順と親の実結合・恒久smoke入口を用意する
  対象: research A8/A9/A10、crates/extension-sdk/examples/observer.rs・packages/extension-sdk/examples/observer.mjsとnew display examples、現在通知のSDK codec.rs/wire.mjsと単独tests（D9）、crates/server/tests/extension_common/mod.rs、web/tests/harness.ts/new display-browser.spec.ts、scripts/smoke/.aidev/config.yml、new docs/display.mdとREADME入口
  依存: T4, T5, T6
  AC: AC1, AC3, AC4, AC5, AC6, AC7, AC8, AC-I1, AC-I2, AC-I3, AC-I4, AC-I5
  検証: 実Rust/Node SDKで動く現在display set/send/action/closeの例、readiness/queuedと実行の違い・二条件/既定false・限界・操作結果/安全を記述。親がreal screen grant/actual API/body/frame.ready/served Vue/実作者を通すE2Eと新恒久display smokeを実行できるよう用意する。子ではcompile/単独SDK契約/fixture準備まで、親が全結合・既存全browser/全smokeを受入する。
- [x] T9: 同じ表示IDの作者更新でも利用者の開閉選択を保持する
  対象: cross R1、web/src/display-client.ts::metadata/collapse、display-client.test.ts/display-ui.spec.ts、docs/display.md
  依存: T3, T4, T5, T7
  AC: AC4, AC5, AC6, AC-I1, AC-I4, AC-I5
  検証: user collapse/openを作者の次のset/version/初期collapsedと分離し、同じface idなら保持。RPC/body/portのtarget version fenceは維持。閉じたままの更新では新body/frameを作らず、開けばcurrent版を取得。面不在/新idは初期collapsedを使い、mapは現在の最大64面に有界。変更前named FAILED、個別負対照/exact復元、taskcheck/local commitとcross R2を実施する。
- [x] T10: display RPC応答の停止でPTY購読解除を阻害しない送信キューにする
  対象: 親統合初回2件FAILED、web/src/client.ts::control、web/tests/client.test.ts、既存browser.spec.ts:302/364
  依存: T2, T3, T9
  AC: AC4, AC5, AC6, AC7, AC-I5
  検証: 同じ80ms送信ペースと全体32queued/inflight上限・実reply同期apply・epoch fenceを保ち、display_subscribe/display_frameだけは送信済み後の応答を次control送信の条件にしない。実未応答displayの後でもpane_unsubscribeを送る単独回帰/変更前FAILED/一箇所negative/exact復元、実browser2件とSDK3件を含む全browserを再検証。重要taskcheck/local commit、最終独立修正再reviewを行う。
- [x] T8: 単独consumerの正式検証/独立review/親引継ぎを完了する
  対象: T1〜T7、test-result/review/walkthrough、committed外部worktree/scoped smoke、親進捗
  依存: T1, T2, T3, T4, T5, T6, T7, T9, T10
  AC: AC3, AC4, AC5, AC6, AC7, AC8, AC-I1, AC-I2, AC-I3, AC-I4, AC-I5
  検証: test/reviewで消化。単独protocol/transport/owner/DOMのscoped確認、32bit/64bitと資源/取消/設定不明/焦点世代、重要負対照/全横断/fresh final/修正再review/strict verify。actual兄弟producerとの全結合は未検証穴と親実行入口を対応させ、review後は親統合testへ自動前進する。
