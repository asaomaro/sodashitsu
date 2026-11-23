# タスク · Vueのローカル連携の線

- [x] T1。現行の線DTOと範囲、初期値、開始時点・編集・最新の項目比較とClientの物理WS順序・世代を実装する。独立点検対象。
      対象: `web/src/{graph-links.ts,client.ts}` と関連するVitest / [A1](research.md#a1--固定typescriptの入力と競合) [A2](research.md#a2--現行のvueとrust)
      依存: なし
      AC: AC1, AC2, AC3, AC4
- [x] T2。既存 `LocalGraph` に線の管理と設定フォーム・確認、フォーカスと実WS変更、競合からの再読取りを結線する。独立点検対象。
      対象: `web/src/components/{LocalGraph.vue,WorkspaceSession.vue,GraphLinksPanel.vue}` / [A1](research.md#a1--固定typescriptの入力と競合) [A2](research.md#a2--現行のvueとrust)
      依存: T1
      AC: AC1, AC2, AC3, AC4
- [x] T3。配布Vueと固定Rust・実PTYを使い、二文脈の線の変更、応答の遅延、開閉・フォーカス、端末の通常入力を確認する。ブラウザーのDOMと送受信に根拠を残す。
      対象: `web/tests/graph-links.spec.ts` と `web/playwright.config.ts`、既存 `web/tests/notifications.spec.ts` の実SSH確認、`docs/server-runtime.md` と検証記録 / [A3](research.md#a3--実描画と試験)
      依存: T2
      AC: AC1, AC2, AC3, AC4
