# 調査 · SSHの接続先から届く質問

## 調査の問い

- Q1. TypeScript版で質問を受け取る接続の範囲と、Rustの既存質問サービスで同じ振る舞いを支える部品は何か。
- Q2. 実SSHのサーバー間で認可と回線の寿命をどこで確認しているか。フォームと回答に必要な通信上限はいくらか。
- Q3. Aで選んだマシンが変わる際に元の画面を廃棄する箇所と、実SSHで検証する足場はどこか。

## 判明した事実

- F1. 固定TypeScriptの `packages/server/src/machine/machines.integration.test.ts` 400〜435行では接続先を表示中のdesktop接続が質問を購読し、一覧側のexternal接続を拒否する。質問はBの `packages/server/src/ask/AskService.ts` で所有し、回答と取消で同じpendingを終える。 `packages/server/src/panesocket/askOp.ts` は同サービスの非公開入口を使う。
- F2. Rustの `runtime/pane_invocation/question.rs::serve` が実ペインの資格に結び付いた要求を読む。 `runtime/questions.rs::Broker::{register,open}` と `Screen::{list,read,respond}` が保留と最初の確定を所有する。現在の `register` は同じサーバーでの通常ログインに制限される。回答の型は `crates/protocol/src/pane_question.rs` にある。
- F3. `runtime/bridge/dispatch.rs::admit` はprivate Unixで認証済みのTerminalClient actorとWS用channelを確認してBの既存routerへ入る。 `runtime/bridge/realm.rs::detach` は旧actorを閉じ、旧ClientLeaseを失効させた後にだけresumeを許す。同一realmを再開してもactorは新しく、旧actorは復帰しない。通常のブラウザー資格とはB内部署名の種類が異なる。
- F4. `runtime/ws.rs::client_message_bytes` と実requestのフィルターはBのactorからの質問を明示的に拒否し、通常の枠は16KiB。現行質問の回答上限は48KiB、WSの回答本文の枠はDTO分を足した `ws/questions.rs::RESPOND_BYTES`。A側の `machines/proxy/websocket.rs` はserverの `STATE_BYTES` を受信用の上限に使う。実SSH自体の送受信は有界muxにより複数フレームに分かれる。
- F5. `web/src/App.vue` は接続先を変えると `viewKey` が変わる `WorkspaceSession` を使う。 `WorkspaceSession.vue` は現在 `remote` 時に質問画面を作らず、ローカルは既存 `QuestionScreen` をreadyで登録し切断時にresetする。既存の質問ダイアログを使えば、操作とキーボードの振る舞いも引き継げる。
- F6. `runtime/lifecycle.rs::ConnectionGrant::publish` と `AuthService::with_current_session_owner` は現在のWS接続と同じ検証済みセッションの保持を短い同期効果に使える。Bの物理回線が切れた際のactor失効と、同一realmの再接続の前後を混同しない確認が追加で必要。
- F7. `scripts/smoke --machine-web`、`web/tests/machine-workspace.spec.ts` は配布Vueと二つのRustサーバー、実OpenSSHでの通常のPTY・切断復旧を検証する。 `web/tests/pane-questions.spec.ts` は実端末から子CLIを起動し、フォーム、通知、回答の観測を行う。

## 影響範囲と実装アンカー

- A1. BのWS資格、回答上限と効果の確定。 `crates/server/src/runtime/{bridge/realm.rs,ws.rs,ws/questions.rs,questions.rs,panes/question.rs}`
- A2. 機能宣言とブラウザーでの購読。 `crates/machines/src/control.rs::CAPABILITIES`、`web/src/machine-model.ts`、`web/src/components/WorkspaceSession.vue`
- A3. 実認証と物理切断、既存ローカル動作の回帰。 `runtime/bridge/service_tests.rs`、`web/tests/{machine-workspace,pane-questions}.spec.ts` と既存の隔離SSH fixture

## 実現性とリスク

現行の端末用WS経路は到達可能で、質問の唯一の状態をBに置いたまま画面を結線できる。通常端末の枠や別roleへ入力上限を広げないこと、元actorの失効から最終効果までを順序づけること、Aの一覧が質問を受ける画面にならないことを設計で明示する。
