# Vueの接続先管理とワークスペース切替

ヘッダーから接続先とワークスペースを選び、通常の端末画面でその実行を操作する。管理画面は接続元のログインに属し、ワークスペースの画面は選択した接続先の権限に属する。

```mermaid
flowchart LR
    Picker[接続先の選択] --> Check[現在の編集と未確定操作を確認]
    Check --> Scope[接続元で現在のscopeを開く]
    Scope --> Workspace[選択先専用のワークスペース]
    Workspace --> Bound[同じscopeと物理接続のHTTP・WebSocket]
    Manager[接続先の管理] --> Root[接続元の実ログイン]
    Root --> Receipt[同じ操作IDを明示照会]
```

- [`web/src/App.vue`](../../../../web/src/App.vue) の監視は、選択中の接続先を維持する。物理接続が変わった場合は、同じ実行主体のscopeを再確認してから端末を復旧する。別のserver instanceでは画面を保ち、選び直しを待つ。
- [`web/src/machine-scope.ts`](../../../../web/src/machine-scope.ts) は、発行時の物理接続IDをHTTPのヘッダーとWebSocketのパスに載せ、scopeごとの経路を使う。相手が返すcapabilityで参照できるツールを限定する。
- [`web/src/components/WorkspaceSession.vue`](../../../../web/src/components/WorkspaceSession.vue) は各ownerの終了を待ち、同じ接続先内の切替が失敗した場合に元のペインとファイル編集を復元する。
- [`web/src/machine-operations.ts`](../../../../web/src/machine-operations.ts) は操作の応答が途切れた場合も、現ログイン・元の起動・既知IDの組で管理する。復帰に使う完了は、対象IDの明示照会に限る。

実ブラウザーの範囲は `test-result.md` に記録した。OS認証・ブリッジ・SSH子・CLI・Vueの共同受入は親で行う。別OS、別UIDの実プロセス、正式な資源比較には個別に証跡が必要になる。
