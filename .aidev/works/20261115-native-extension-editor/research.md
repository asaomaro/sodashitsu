# 調査: 登録編集Vueの現在契約と操作

## 調査の問い
Q1: 現在のread/edit/resultのshapeと上限は何か。Q2: JSON編集が全field/不正入力を黙って変更しないか。Q3: client/画面の取消・結果・focusをどう所有しているか。Q4: 既存の操作規範と実browser検証をどう再利用するか。

## 判明した事実
- F1: backendはPOST /api/v1/extension-registrations/{read,edit,operation}。Target user/project(workspace UUID)、read8field、source versionは64hexで承認digestとは別。edit128KiB限定、read128KiB、record16KiB。実same-session WS headerが変更に必要。`crates/server/src/runtime/http/registrations.rs` large_edit/edit_grant/parse/current_entry/requestと`docs/extensions-registration.md`「現在の登録を編集するHTTP API」、`crates/server/src/runtime/extensions/registration.rs` Target/Descriptor/valueをrootが直読した。
- F2: canonical Entryはid/execution/description/enabled/allow/main_view/views/on_unresponsive/cwdの9field。JavaScriptはnode:nullを含む。現在default/permission/path/scope/16entries/64KiB/深さ8/node4096をbackendが検証。`crates/extension-host/src/registration/wire.rs` EntryData、`registration/mod.rs` Execution/validate、`docs/extensions-registration.md` current model。
- F3: `web/src/extensions.ts` registrationは完全canonical Entryのstrict validatorでcandidateに使われる。現在private。新read documentにも同じvalidatorを使える（変更案）。`web/src/protocol.ts:149` parseJSONはbyte/深さ64/UTF8 scalarと構文だけで、JSON.parse前の重複keyや数値overflowは拒否しない。通常JSON.parse→JSON.stringifyでは重複/1e400等を別内容へ変える。新入力は生JSONを保持してserver native parserへ届ける必要がある（設計上の帰結）。既存のHTTP応答parserを互換目的で増やす必要はない。
- F4: `web/src/client.ts:121` httpは12秒、readOnly取消、bounded response/UTF8/parseJSON、mutationの通信例外はoutcome_unknown。`client.ts:406` extensionRead/operation/changeはready/epoch照合、変更は現在connection header、受信recordはintentと照合。既存controlのstrict change/error validatorは登録操作を受けない。新namespace用validator/clientが必要。
- F5: `web/src/components/ExtensionManager.vue` stopRead/cycle/submit/watchはserial観測、generationで遅いreadを捨て、accepted意図をclose後も保持する。`web/src/App.vue:189` auth_requiredはLoginViewへ切替、managerをunmountしてprivate状態を消す。既存managerを巨大化する必要はない。App input/openModal/PaneView/PaneLayoutのextensionOpen blockingとfocusRevision、survivor guard、queued native close guardは新dialogにも適用が必要（`App.vue:97,105,113,182,209`）。
- F6: 元の固定参照176b20258の`packages/web/src/components/ExtensionSettings.vue`は状態/ログ/有効/承認を提供するが登録CRUD editorではない。参照は機能理解のみ、旧wire/styleへ一致させる要件ではない。nativeの全current fieldsを編集できる小さいJSON editorと実行種別の入力例で要件を満たせる（実装案）。
- F7: `web/tests/harness.ts`は隔離state/実binary/port/current埋込asset bytes照合、資格情報非表示。`web/tests/extensions-browser.spec.ts`は実Rust/Node、実WS/HTTP、遅いreply/close/reconnect/project承認/390px/keyboardを検証し、既存40本の一部。`web/playwright.config.ts`明示2spec、単一worker/retry0。新specは明示追加が必要。`scripts/smoke --web`は実peer+server release buildと全browser、外部driverはweb buildしてから全18smoke。現config timeout240秒、既存40は2.9分。

## UIの規範と採否の材料
2026-11-15にrootが一次ページを開き、内部コードとは別に確認した。
| 規範 | 開く/確定/取消 | keyboard/focus |
|---|---|---|
| [WAI APG modal dialog](https://www.w3.org/WAI/ARIA/apg/patterns/dialog-modal/) | modal内で操作、明示close | Tab循環、Escape、見出しへの初期focusが適する長文もある |
| [WAI APG button](https://www.w3.org/WAI/ARIA/apg/patterns/button/) | 明示buttonで実行/取消 | Enter/Space、閉じたら起点、文脈変更なら次の起点 |
| [MDN native dialog](https://developer.mozilla.org/en-US/docs/Web/HTML/Reference/Elements/dialog) | showModal()/close()/cancel | 背面inertはbrowserが提供。dialog本体にtabindexを付けない |
採用候補は既存同様のnative dialog。入力欄と確認は同じdialogのstage切替、確認の初期focusは取消、長文の初期focusはh2。保存中でもEscape/closeは観測を閉じるだけでaccepted取消を主張しない。Enterのtextarea改行を確定へ変えず、操作buttonを明示する。UI normsと現コードの矛盾はなく、Appの追加blockingを実browserで確認する。

## 影響範囲 / 実現性 / リスク
変更見込: registration専用model/client、現在Entry validatorのexport、editor Vue、Appの入口とblocking、style、unit/browser/fixture/spec設定、利用手順とsmoke timeout。12〜16 product files、backend変更は不要。最大文書+pathをreadで128KiB、input raw64KiB、edit合計128KiB、record16KiBとする。
リスクは重複JSONの黙った正規化、別namespace recordの受入、送信中のclose/reconnect/session失効、workspace変更時の古い確認、focus復帰の競合。新たな無制限pollerや任意pathを作らない。新browser追加で全--webが240秒を超える見込みなので、必要時間に合わせた有界timeoutをdesignで明示する。

## 実装アンカー
- A1: `web/src/extensions.ts` registration/candidate — canonical Entry検証。旧Control operationRecord/changeは緩めない。
- A2: `web/src/client.ts` http/requireReady/extensionRead/changeExtension — epoch/header/outcome。同classへ登録APIを追加。
- A3: `web/src/protocol.ts:149` parseJSON/text/object/uuid — byte/scalar/syntaxとstrict envelope。
- A4: `web/src/App.vue` extensionOpen/input/openModal/PaneView/PaneLayout/auth v-if — 新dialogの入口と一貫した入力blocking。
- A5: `web/src/components/ExtensionManager.vue` focus/stopRead/watch/closed — 既存patterns、変更を避ける小さい独立editor候補。
- A6: `web/tests/harness.ts`と`extensions-browser.spec.ts` — 隔離fixture、実peer、browser観測・遅延。
- A7: `crates/server/src/runtime/extensions/journal.rs:120` store_error/error_code、`registration.rs` Descriptor — new recordの固定codeと生成key/change。
- A8: `web/playwright.config.ts`、`.aidev/config.yml`、`scripts/smoke --web` — 明示browser追加と終了時間。

## 実装時の注意
元repo/固定参照はreadonly、既存target/vendor targetをstageしない。backdropやcloseで送信を取消成功と表示しない。新inputをJSON.stringifyで再生成するとraw duplicate/overflowが失われるため、確認・送信までexact rawを保持。source versionと承認digestを混同しない。readは後続の実行再読込操作ではない。

## designへの申し送り
native dialogを独立componentとして常時mounted（auth v-else内）、明示read→raw Entry編集/完全確認→single accepted intent/resultとする。草稿を背景更新で破棄しない。旧controlのvalidatorへ登録descriptorを加えず、新namespace用のstrict型を作る。状態所有と表示/APIが跨るため短いarchitectureを実施する。current package/servicesはscope外。新規文書/Entryのoptional/defaultはcurrent通常機能で、旧reader/aliasを作らない。
