# タスク · ローカル完了線の配送履歴

- [ ] T1。履歴を Hub に記録する。受付順と上限、記録の所有者、確定と返金、削除と再起動、Unicode のプレビューを実装する。独立点検対象。
      対象 `runtime/panes/{hub,graph_jobs,graph_delivery,graph_history}.rs`。履歴の単体試験を `cargo test --locked -p sodashitsu-server --lib graph_history` で実行し、51件目で受付順の最古が消えること、同時刻の新着優先、時計逆行でも保持は受付順・取得は時刻順となること、絵文字が200スカラー目で切れることを確認する。[固定の履歴](research.md#a1-固定のtypescript)
      依存: なし
      AC: AC1, AC2, AC4
- [ ] T2。管理 WS の履歴取得を実装する。通常 grant と応答の資格確認、現行の線、件数とバイト数の上限、未指定と不正値を検証する。独立点検対象。
      対象 `runtime/{ws,ws/graph}.rs` と Hub の既存管理経路。`cargo test --locked -p sodashitsu-server --lib graph_history` で制御文字のエスケープを含む応答を作り、既存のWSバイト上限内で最新の連続した行を返すことを確認する。[現在の入口](research.md#a3-現行の利用者入口)
      依存: T1
      AC: AC2, AC3, AC4
- [ ] T3。ローカル Vue の線管理から履歴を読み、現在の接続と線の切替に従って状態と結果を描画する。配布アセットを更新する。独立点検対象。
      対象 `web/src/client.ts`、`WorkspaceSession.vue`、`GraphLinksPanel.vue` と固定画面の履歴。[現在の入口](research.md#a3-現行の利用者入口)
      依存: T2
      AC: AC3, AC4
- [ ] T4。実WSから配送履歴を取得する。実PTYで本文とEnterを受けた場合は送信済み1件とプレビューを確認する。本文後の手動入力でEnterが止まった場合は部分1件、書込み確認の途絶は結果不明1件、予約保存の拒否は書込みなしで予約失敗1件とし、それぞれプレビューがないことを確認する。停止と削除、再起動、認証拒否を確認する。実Chromiumで同じ接続の線切替と接続の交代後に、保留していた旧応答を解放して現行の表示を確認する。
      対象 `runtime/ws/graph/tests`、PTY所有者の試験と `web/e2e` のグラフ管理シナリオ。`cargo test --locked -p sodashitsu-server --lib graph_history` を実行する。配布アセットの更新後、webで `SODA_SERVER_BIN=<固定候補> node node_modules/@playwright/test/cli.js test tests/graph-links.spec.ts` を実行する。[現在の実装](research.md#a2-現行rust)
      依存: T1, T2, T3
      AC: AC1, AC2, AC3, AC4
