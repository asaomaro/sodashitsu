# タスク · Webから新しいGit worktreeに会話を分岐

- [ ] T1。管理クライアントに候補と開始の型、Gitの確認値、結果と子の照合、通常接続の一度の送信を追加する。独立点検対象。
      AC: AC1, AC2, AC3
      対象: web/src/agent-fork.ts、web/src/client.ts、関連型試験
- [ ] T2。既存の確認ダイアログにモード・ブランチ・候補・Git結果を加える。候補の失効と子端末のrun照合、IMEとフォーカスをつなぐ。独立点検対象。
      AC: AC1, AC2, AC3
      依存: T1
      対象: web/src/components/WorkspaceSession.vue、AgentForkDialog.vue、web/src/fork-messages.ts
- [ ] T3。固定サーバーとVue配布版の実Git・実PTYをブラウザで検証し、既存経路と負の対照、利用手順と最終独立レビューを記録する。
      AC: AC1, AC2, AC3, AC4
      依存: T2
      対象: web/tests、docs/server-runtime.md
