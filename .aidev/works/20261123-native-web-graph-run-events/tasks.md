# タスク · グラフの線と配送履歴を更新

- [x] T1。通常Clientの厳密な配信パーサー、同一接続の登録・解除の直列化、応答保留中の終了、購読ID、番号の順、欠落と再登録を実装する。古い接続と別機器、u64、型、解除失敗を確認する。送信済みの登録と解除のそれぞれで応答期限を超え、旧接続へ後続の登録を送らず接続交代で購読を回収することを確認する。独立点検対象。
      対象 `web/src/{client,graph-history,protocol}.ts`、`web/tests/client.test.ts`。[現在の受信路](research.md#a2-現在のvueと所有)。試験は `pnpm --dir web test tests/client.test.ts` と `pnpm --dir web typecheck`。
      依存: なし
      AC: AC1
- [x] T2。現在のグラフ画面に購読を結び、線ごとの結果と1500msの期限を描画する。現在の設定に結び付け、最新結果、削除と終了、短い結果のラベル、動きを減らす設定、既存フォーカスを確認する。
      対象 `web/src/components/{WorkspaceSession,LocalGraph,GraphEdges,GraphLinksPanel}.vue`。[固定版の表示](research.md#a1-固定版とrustの通常管理接続)。試験は `pnpm --dir web typecheck` と、T4の配布アセットでの実ブラウザー。
      依存: T1
      AC: AC1, AC2
- [x] T3。開いた選択線の履歴だけを取り直す。取得中に結果を受けた場合の追加一回、欠落の旧読取りと追加要求の同期失効、再登録後の最新取得、古い線・接続、手動更新を確認する。状態と順序の独立点検対象。
      対象 `web/src/components/{LocalGraph,GraphLinksPanel,GraphLinkHistory}.vue`、`web/src/{client,graph-history}.ts` と `web/tests/client.test.ts` の登録確定通知。[取得の所有](architecture.md#所有)。試験は `pnpm --dir web typecheck` と、T4の実ブラウザーでの応答保留。
      依存: T1, T2
      AC: AC1, AC2, AC3
- [ ] T4。追跡する配布アセットを作り、固定Rust実バイナリの通常ログインと実Chromium二画面、隔離Codexの実PTYで、送信済みと本文・Enter、行、1500msと動きを減らす設定を確認する。登録応答の保留中に閉じ直し、旧解除が新規登録より先であり旧結果を採用しないことを確認する。取得中に新しい結果を届け、重複なしに最新行を再取得し、離れた線・接続の履歴を表示しないことを観測する。欠落時に旧応答を失効させ、再登録後に画面と履歴が回復することを確認する。同じ線に1500ms以内に次の結果を届け、ラベルが更新されて以前の期限では消えないことを観測する。線の削除とグラフの終了で結果と期限の作用が消えることを確認する。現行の線とフォーカス、通常入力の退行と、古い結果・履歴の負の対照を確かめる。
      対象 `web/tests/{graph-links.spec.ts,graph-local.spec.ts}` と `web/dist/assets/app.{js,css}`。[外部起動](research.md#a3-実機検証と配布)。試験は `pnpm --dir web build`、`pnpm --dir web test`、`SODA_SERVER_BIN=<固定候補からビルドしたsodaの絶対パス> pnpm --dir web exec playwright test tests/graph-local.spec.ts tests/graph-links.spec.ts`。
      依存: T1, T2, T3
      AC: AC1, AC2, AC3, AC4
