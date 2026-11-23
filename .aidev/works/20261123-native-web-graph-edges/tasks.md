# タスク · ローカル連携線の描画

- [x] T1。固定版の線の計算、平行線の離隔、印を現行Vueの型に持ち込み、実際のノード矩形の縁に合わせる。独立点検対象。
      対象 `web/src/graph-edge-geometry.ts` と固定 `packages/client-core/src/graph/geometry.ts`。頂点、向き、対向線と複数線、斜めの実矩形の境界を純粋計算で確認する。試験は `pnpm --dir web test tests/graph-edge-geometry.test.ts`。[参照](research.md#a1-固定-typescript-の連携線)
      依存: なし
      AC: AC2, AC4
- [ ] T2。ローカルの現行接続で線を取得し、画面の世代、管理が取得・保存した確定値、更新、拒否と確定不能、失敗時のノード移動を管理する。同じ接続の要求世代と改訂、接続交代を検査する。独立点検対象。
      対象 `web/src/components/{LocalGraph,GraphLinksPanel,WorkspaceSession}.vue` と `web/src/client.ts::graphLinkSettings`。[参照](research.md#a2-現行-vue-と管理経路)
      依存: なし
      AC: AC1, AC3, AC4
- [ ] T3。実DOMの矩形とT1・T2の線を結び、線種・向き・停止・出力や代理の強調・線の読み上げを描画する。サイズ変更とノード更新に追従し、選択と入力の操作を保つ。
      対象 `web/src/components/LocalGraph.vue` と描画部品。ブラウザーが入力を受ける面と描画を分ける。[参照](research.md#a3-描画と検証)
      依存: T1, T2
      AC: AC2, AC3, AC4
- [ ] T4。実Chromiumで斜めの端点・折返し・狭い窓の実座標、並行線と向き・停止、確定設定の変更と削除、取得競合と旧接続の応答を保留して再投入し、拒否・保存結果不明時の表示を確認する。ノードの寸法を保った並べ替え後に端点が移動し、片端のノードを閉じたら線も消えることを観察する。線設定の読取りを失敗させて線が隠れた状態で、ノードを選んだあとのフォーカスと移動先の実PTYへの入力を確認する。ブラウザーのアクセシビリティ上の線名と状態も確認する。
      対象 `web/tests/graph-links.spec.ts` と `web/tests/graph-local.spec.ts`。`SODA_SERVER_BIN=<固定候補> node node_modules/@playwright/test/cli.js test tests/graph-links.spec.ts tests/graph-local.spec.ts` を web で実行する。対象のアセットは `pnpm --dir web build` で生成する。
      依存: T1, T2, T3
      AC: AC1, AC2, AC3, AC4
