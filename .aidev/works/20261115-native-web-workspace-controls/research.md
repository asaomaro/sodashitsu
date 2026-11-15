# 調査: Webワークスペース操作

## 調査の問い
- Q1 現行選択・入力・mutationの所有境界は何か。
- Q2 タブと確認/入力dialogの標準的操作は何か。
- Q3 backend現在契約への結線と検証の起点は何か。

## 判明した事実
- F1 `web/src/client.ts::select/publish/control/clear` は単一selected subscriptionを所有し、切替/epoch変更で旧入力を捨て、描画完了後のみACKする。state_changedはdocument更新でfocusに追随しない。`App.vue::watch(items)/choose/confirm` がUI選択とdialog処理を所有する。
- F2 `client.ts::http/create/remove` はCookie/current API、12s期限、64KiB応答予算、厳密なshape、mutation再送なし。`protocol.ts::object/uuid` で現在UUID/fieldを検証できる。
- F3 `docs/server-runtime.md` 構造操作節と `crates/domain/src/operations.rs::Edit/EditOutcome` がfbcc166の現在契約。add/split成功はID、closeはclosed:true、metadataはupdated:true。cwd/shell必須絶対path、各操作はglobal explicit intent。
- F4 `App.vue` はnative dialog、pendingはcomponent lifetime、送信前入力をcaptureする。`TerminalPane.vue` はblocked時に入力を分離し、初回paint後にfocusする。`style.css` はflexと680px以下のmobile selector。
- F5 `web/tests/browser.spec.ts` は隔離server/state・配信JS bytes一致・実DOM/PTY/frame観測を持つ。`playwright.config.ts` はこの単一specを検出しworkers1。`client.test.ts::fixture` はHTTP/WS注入可能。scripts/smoke --webは既存全browserを起動する。

## UI規範（root一次確認、2026-11-15）
- W3C APG Tabs Pattern: https://www.w3.org/WAI/ARIA/apg/patterns/tabs/ — 左右でtab focus、Space/Enterで手動確定。描画に遅延がある場合は手動確定が適する。tablist/tab/tabpanelの対応、選択とfocusは別。
- APG手動tab例: https://www.w3.org/WAI/ARIA/apg/patterns/tabs/examples/tabs-manual/ — roving tab stop、左右循環/Home/End、確定後のみpanel変更。見本コードをコピーするのでなくrole/相互作用を採用する。
- APG Modal Dialog: https://www.w3.org/WAI/ARIA/apg/patterns/dialog-modal/ — focusを内部へ、Tab循環/Escape、閉鎖後openerまたは論理的後継。破壊操作は安全側へ初期focus。
- HTML Standard dialog: https://html.spec.whatwg.org/multipage/interactive-elements.html#the-dialog-element — showModal/close、明示初期focus、open属性の手動除去を避ける。現行native dialogを継続できる。
- 比較: APG tab自動確定は低遅延が前提。一方この製品はPTY unsubscribe/status/subscribe/paint待ちがあり、矢印のたびにinput対象を変えるべきでない。手動確定をdesignへ申し送る。dialogはnative制御とAPGの明示focusが両立する。

## 影響範囲 / 実現性 / リスク
追加依存なし。既存Appへ全formを詰めると処理所有が曖昧になるため、tab表示部品と構造操作dialogを分ける余地がある。accepted promiseはdialogのopen状態から独立して所有し、他選択へ遅い結果で戻さない。tab切替で端末へ自動focusすると左右移動の継続が難しく、操作元を区別する必要がある。

## 実装アンカー
- A1 `web/src/client.ts::http/requireReady/create`, `protocol.ts::uuid/object` — typed構造操作と応答。
- A2 `web/src/App.vue::{choose,openModal,confirm}`, `components/TerminalPane.vue`, `style.css` — 新UI/操作所有/入力分離。
- A3 `web/tests/client.test.ts::fixture`, `tests/browser.spec.ts::test/login/create/state/frames`, `playwright.config.ts` — 実browserとunit。
- A4 `docs/web.md`, `docs/migration/progress.md`, 親tasks — 対応範囲。

## 実装時の注意
背景のserver focus更新をUI選択へ強制しない。dialogを閉じてもpending解除まで次mutationを受け付けず、確定時UUIDを捕捉する。検証中root/external Cargo targetを共有しない。現在配信assetの一致を毎fixture検証する。

## designへの申し送り
UIは明示button/手動tab/native dialog、dragや新popup menuなし。前後移動はrelative before_idへ変換。pane選択はnative select（全tabを一度に何十個もfocus対象にしない）。複数pane同時表示/ratio/zoomは別leafのまま。

## R1修正時の追加一次確認
HTML Standard close steps（上記HTML URLの#close-the-dialog）はcloseイベントをuser interaction taskへqueueする。再open後に以前のcloseが届く順序はnativeイベントモデルで起こり得る。Rootが11/16 JSTに再読し、実browserの再現/現在dialogのopen条件に依拠した（D15）。
