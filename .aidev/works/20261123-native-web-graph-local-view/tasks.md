# タスク · ローカルのWeb連携グラフ

- [x] T1: 現行ローカルの管理接続に一回の読取りを結び、階層、64件、同じ世代を検証する。独立点検対象。
      対象: `web/src/client.ts` とグラフの型 / [A2](research.md#a2--現行の取得と移動) [先行のサーバー受入](../20261123-native-agent-graph-local-projection/test-result.md)
      依存: なし
      AC: AC1, AC2
- [x] T2: ダイアログと既存のペイン選択を結び、現在の所属・開閉・認証・フォーカスを確認する。独立点検対象。
      対象: `WorkspaceSession.vue` とグラフのダイアログ / [A1](research.md#a1--固定typescriptの入場とノード選択) [A2](research.md#a2--現行の取得と移動) [先行のサーバー受入](../20261123-native-agent-graph-local-projection/test-result.md)
      依存: T1
      AC: AC1, AC2
- [x] T3: 配布Vueと実PTYで、通常操作、空、同名、更新、所属変更、ズーム対象の移動、稼働・停止のフォーカスを観測する。確認中の閉じる・更新・切替、未送信入力、遅れた取得、取得失敗の回復と上限は対象を絞った試験でも確認する。
      対象: `web/tests` / [A3](research.md#a3--実ブラウザー)
      依存: T1, T2
      AC: AC1, AC2, AC3
