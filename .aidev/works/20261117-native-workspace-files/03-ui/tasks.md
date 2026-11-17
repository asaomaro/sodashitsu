# タスク: current PJファイルのVue consumer

## 方針 / scope
ACの入力元は親requirements.mdの完了条件AC1〜7/相互作用AC-I1〜5、仕様は親design.mdのAPI/資源/UI/異常系、責務はarchitectureの03-ui。02-runtimeの受入済みcurrent6endpointを直接使う。新しいAPI/権限/台帳やscopeの再決定、旧Node互換は作らない。root実装/一次source照合、重要taskcheck/cross/fresh final、task local commit、途中push無し。単層subtask内なので再splitしない。

## 作業順序 / リスク
strict DTOと有界transport→readonly scope/explorer owner→known document/draft/一回save owner→native modalと既存Appの入力/focus所有→実server DOMと恒久smoke/文書。PJ設定は既存AppManagerを使う。frame用DisplayFocusへmodalを登録しない。native dialog/button/list/textareaを使い、独自ARIA treeや端末を別描画へ置換しない。

Scope/response/doc/draftの世代を区別し、PJ変更/解除/往復・workspace切替/WS世代/閉鎖後に古い結果を採用しない。未保存は明示確認でのみ捨てる。保存は既知文書IDへ一度だけ送信し、unknown/失敗でdraftを保持、手動statusだけで再送しない。server state/effect/cleanupを成功へ丸めない。saved後の新readが自分の文面と違えば外部更新として表示する。同期受理/async結果/焦点復帰を混ぜない。ローカルtext/owner cacheも有限にし、閉鎖やdisposeでowned readを取消・回収する。

## テスト方針
DTO/transport/ownerはvitestで厳密shape/UTF8 byte/depth/node/decoded limit/nullable/ID/path/実SHA256、限界、late/cancel/phase/PJ ABA、単送信・失敗/unknown・manual statusを検証。UI単独は実DOM/ユーザーが見るfocus/keyboard/draftで判定し、actual providerの証拠にしない。T5でprivate HOME/PATH/cwd/state/PJ/portの実serverとserved bundle、実FSを接続し、dirty確認/競合/保存/検索/上下移動/遅い結果/PTY非漏洩をブラウザのDOM/自身のframe・要求で検証する。テスト用別WSの到達をブラウザ更新の合図にしない。

重要guard一箇所変異→actual build/named FAILED→source/bundle exact復元。変異中の別edit/build/review無し。実model/実credentials/稼働server/元repo/固定参照は不変更。Node26でpnpm、web/distはtrackedなのでVue変更後buildしserverもrebuildして埋込一致を確認する。関連display/app/terminalだけの回帰とcommitted外部targetの恒久smoke、重複除外uniqueを記録する。Git/remote/operator/desktop/上位全機能/他OS/性能は未完了のまま。

## タスク
- [x] T1: strict file DTO/JSON budgetとcurrent有界HTTP transportを接続する
  対象: research A6/A7、architecture web/API、crates/workspace-files/src/{values,replies,requests,status,limits}.rs、web/src/client.ts::http/appRead、protocol.ts::object/text/uuid、apps.ts::appJSON、new files.ts/必要なshared json helper、files DTO/client unit tests
  依存: なし
  AC: AC1, AC2, AC3, AC4, AC5, AC7
  検証: exact map/string/mandatory nullable/順序・上限/ReadReply実SHA256、smallとlarge budget、fixed file/common error、response ID/path/epoch照合、same-origin/session POST/GUI grant無し、saveの曖昧結果とreadonly失敗を区別し自動再送無し。既存app/parser既定の回帰。public protocol/共有transportなのでtaskcheck対象。
- [ ] T2: current scopeと一覧/検索/読込を所有する有限explorerを実装する
  対象: research A6、architecture FileClient、new web/src/file-client.ts、Client file methods、protocol.Workspace/phase/generation、owner unit tests
  依存: T1
  AC: AC1, AC3, AC5, AC7, AC-I4
  検証: explicit current workspace/PJのみ、scope→list/search/read、ひとつのowned readonly jobと取消・dispose/finite result、late/閉鎖/PJ変更・ABA/WS世代に別scope結果を採用しない、不要なfocus操作やidle polling無し。scope/所有/状態なのでtaskcheck対象。
- [ ] T3: 文書draftと一回保存/manual statusの状態を実装する
  対象: research A6、architecture FileOperations、new web/src/file-operations.ts、FileClient/Client接点、WriteStatusとowner unit tests
  依存: T2
  AC: AC1, AC4, AC5, AC7, AC-I2
  検証: 読込済み/writable/currentだけ送信、同ID二重save無し、送信中編集/切替凍結、known result/unknown/manual status・error/effect/cleanup、draft保持/明示再読込/破棄、saved後新ticketと外部更新の表示、scope喪失でも既知結果確認を新保存と混同しない。保存/状態なのでtaskcheck対象。
- [ ] T4: native modalとApp導線/dirty確認/keyboard/focusを接続する
  対象: research A6とUI規範、architecture WorkspaceFiles、new web/src/components/WorkspaceFiles.vue、web/src/App.vue::managementOpen/current/input/focus/dispose、必要CSS、served DOM interaction tests
  依存: T3
  AC: AC1, AC3, AC4, AC5, AC6, AC7, AC-I1, AC-I2, AC-I3, AC-I4, AC-I5
  検証: folder button/list/検索path・行/textarea plaintext、未設定案内、dirty移動/再読込/閉じる/Escape確認と初期取消focus、通常改行/貼付/選択とCtrl/Cmd+S/Tab・Enter完結、late結果は入力/focus非奪取、起点消失時の現起点復帰、beforeunload、既存PTYのkey/wheel/paste非漏洩。UI状態/既存共有input所有なのでtaskcheck対象。
- [ ] T5: 実FS→API→served DOMと恒久files smoke/利用文書を仕上げる
  対象: research A6、architecture tests/docs、web/tests/harness.tsとnew files actual spec/専用config、scripts/smoke::--files、docs/workspace-files.md/web.md/progress.md、committed外部worktree
  依存: T4
  AC: AC1, AC2, AC3, AC4, AC5, AC6, AC7, AC-I1, AC-I2, AC-I3, AC-I4, AC-I5
  検証: 実current login/PJ設定/一覧→検索→閲覧→編集→保存/競合・外部更新、実DOMのdirty/世代/focus/PTY非再送、関連app/display/terminal回帰、現bundleと実server一致、恒久--filesへDOMを追加。product規則を追加せずtest/doc-only差分ならAGENTSに従いcrossへ集約。子単独test/cross/fresh final後に親の全結合へ引継ぎ、子deliver無し。
