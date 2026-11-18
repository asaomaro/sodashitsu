# タスク: Vue の接続先管理と接続先ごとのワークスペース

親の設計・受け入れ基準を画面の担当範囲に適用する。通常のVueワークスペースを再利用し、rootアカウントと選択中のワークスペースの所有を分ける。実SSHとserved Vueの共同受入は親T6に集約する。

- [ ] T1: 現在の一覧・概要・操作記録・scopeを検証するクライアントを追加
  対象: research A6、web/src/{machine-model,machine-client,protocol}.ts、runtime/http/machines.rs、runtime/machines/metadata.rs
  依存: なし
  AC: AC1, AC2, AC3, AC4, AC6, AC7, AC8, AC9
  点検: taskcheck（有限・重複拒否、actual元caller/世代、結果照合、再送なし）。
  検証: 厳密JSONとbyte上限、変更後応答不明と既知receiptの区別、異なる起動/peer/revision/reply、capabilitiesと公開errorの検査、無効なscope拒否。
- [ ] T2: rootアカウントとワークスペースの所有を分け、接続先へHTTP/WSを固定
  対象: research A6、web/src/{App.vue,client.ts,machine-scope.ts,components/WorkspaceSession.vue}、各既存ownerの生成とdispose
  依存: T1
  AC: AC3, AC4, AC5, AC6, AC7, AC8, AC9, AC-I4, AC-I5
  点検: taskcheck（不変のview主体、現在のscope、root操作とremote許可経路、実input/runの所有）。
  検証: 既存local単独の回帰、同一UUIDの二view分離、Bの実WS lease、失効したfetch/ACK/input/resize拒否、同peerへの復旧で既存DOM保持、新peerで停止、未対応ownerを起動しない。
- [ ] T3: 接続先とワークスペースの切替、未保存と結果未確定を処理
  対象: research A6、web/src/{App.vue,machine-scope.ts,components/MachinePicker.vue,components/WorkspaceSession.vue,file-operations.ts,app-operations.ts}
  依存: T2
  AC: AC2, AC4, AC5, AC6, AC7, AC8, AC9, AC-I1, AC-I2, AC-I3, AC-I4, AC-I5
  点検: taskcheck（同一peerと別peer、競合する選択、有限ledger、旧owner非介入）。
  検証: 現在PC/実接続先/実workspaceを明示、失効で入力停止と手動復帰、dirty/unknown確認の既定は戻る、結果やドラフトの漏洩なし、退避した結果の元所有/ID保持。キーボードで一覧を選び、切替確認を実行・取消できる。64件保持しているときは新規の未確定結果を捨てて切替せず、期限で枠が空いた後に再開できる。旧ownerの遅延応答で新しい画面やfocusが変わらないことを確かめる。
- [ ] T4: 接続先の管理dialogを公開
  対象: research A6、web/src/{App.vue,components/MachineManager.vue,style.css,machine-client.ts}、既存のnative form/modal/focus
  依存: T1, T3
  AC: AC1, AC2, AC6, AC8, AC9, AC-I1, AC-I2, AC-I3, AC-I4, AC-I5
  点検: taskcheck（管理の確認/receipt、重複防止、IME/focus/input境界）。
  検証: native入力・選択・決定・取消、失敗の理由、保持中の同一intent、元のfocusと他modal、Tab/ShiftTab・Enter/Space・IME・Clipboard・Wheel、inactive terminalに送らない。
- [ ] T5: 接続先の通常ワークスペースと読取ツールを検証
  対象: research A6、web/src/{components/WorkspaceSession.vue,components/WorkspaceFiles.vue,file-client.ts,work-client.ts,agent-client.ts}
  依存: T2, T3, T4
  AC: AC3, AC4, AC5, AC6, AC7, AC9, AC-I1, AC-I4, AC-I5
  点検: taskcheck（実WS/PJ、readonlyを表示と処理で強制、未対応route/ownerの排除）。
  検証: workspace並び・作成・端末入力/resize、別peer stale、実Bファイル一覧/内容/検索・read-only・閲覧からの復帰、スキル・エージェントの読み取り、unsupported local代用なし。
- [ ] T6: ブラウザー回帰・利用手順・恒久起動確認を整える
  対象: research A7、web/e2e、webのPlaywright設定、scripts/smoke、.aidev/config.yml、docs/machine-bridge.md
  依存: T1, T2, T3, T4, T5
  AC: AC3, AC4, AC5, AC6, AC7, AC8, AC9, AC10, AC-I1, AC-I2, AC-I3, AC-I4, AC-I5
  点検: docs/試験をcrossへ含める。実装とは別コンテキストの最終独立レビュー。
  検証: 既存local回帰とserved Vue、JS/CSSのbuildとserved内容一致、browserから送信したframe/PTY/フォーカスを観測、SHA付き負対照、独立worktreeでの起動。全15ACの実SSH共同受入は親T6で消化する。
