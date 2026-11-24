# タスク · 連携グラフの自由配置

- [x] T1。確定したグラフ配置の読込みと保存の戻り値を検証する。通常管理ソケットの同じ世代と既存のグラフ待ち行列を共用し、現在の一覧を確定配置の取得へつなぐ。取得が失敗して一覧だけが読める場合を扱う。単体では違法な位置と枠、現在外のID、重複、欠落、旧応答と待ち行列の直列化を検証する。管理資格エラーでは現在の表示と確定値を破棄する。 `pnpm --dir web build` とClient試験を実行する。独立点検対象。
      AC: AC1, AC3
      対象: web/src/agent-graph.ts、web/src/client.ts、web/src/components/WorkspaceSession.vue、web/tests/{client.test.ts,graph-local.spec.ts}、web/distの配布資産
- [x] T2。広い画面に枠とノードを描き、狭い画面と未配置で一覧を保つ。現行TypeScriptの座標とパン・ズーム・全体表示を移植し、純粋な座標関数を検証する。関連する描画変更から既存の線を測り直す。実矩形、異なる倍率、座標が遠く離れた場合を確認する。座標変換と線の再測定は独立点検対象。
      AC: AC1, AC4
      依存: T1
      対象: web/src/components/{LocalGraph,GraphEdges,GraphPlacementCanvas,GraphPaneCard}.vue、web/src/graph-viewport.ts、関連単体テスト、配布資産
- [x] T3。既存TypeScriptの閾値、捕捉、座標の吸着、Esc、矢印とShiftを使い、ペインと枠を動かす。仮の位置と確定結果、現行改訂の条件を保つ。元の点と所属が変わらない既知の競合だけ一度再試行し、結果不明では読取りだけを行う。別接続からの競合、結果不明、再試行と打ち切りを検証する。線の管理や端末へのフォーカス復帰と入力を守り、編集を停止しても旧ポインターのクリックを端末選択に使わない。送信前の仮編集、保存待ち、明示拒否、保存結果不明の場合の再読取りを表示で区別し、仮位置の解除と確定位置の表示を確認する。独立点検対象。
      AC: AC2, AC3
      依存: T1, T2
      対象: web/src/components/{LocalGraph,GraphPlacementCanvas,WorkspaceSession}.vue、web/src/components/usePointerDrag.ts、web/src/{graph-placement,graph-viewport}.ts、関連単体テスト、配布資産
- [x] T4。固定コミットの外部作業ツリーで `pnpm --dir web build` とRustリリースを実行し、配布ページを通常のChromiumで開く。 `pnpm --dir web exec playwright test tests/graph-local.spec.ts tests/graph-links.spec.ts` で実際の描画とWSフレームを観測する。別接続の競合で一回再送する場合と再送0回、結果不明の再取得と再送0回をWS送信と最新の描画で判定する。座標追従と結果不明の再送をそれぞれ誤らせた候補をビルドし、対応試験の失敗を観測後、ソースと配布資産を復元して固定コミットと一致することを確認する。固定外部で `aidev smoke` と独立最終レビューを行う。
      AC: AC1, AC2, AC3, AC4
      依存: T1, T2, T3
      対象: web/tests/{graph-local,graph-links}.spec.ts、検証記録

- [x] T5。横断点検の指摘を修正する。配置側から線の確定改訂も合わせる。一つの描画面で配置済みと未配置の線を描き、ビューポート外のカードを描画面へ漏らさない。線・履歴・選択の資格エラーで表示を終え、保存中に狭幅へ切り替わってもカードのフォーカスを保つ。実Chromiumで前後の線の停止状態、配置と未配置の線、資格エラーと保存中のフォーカスを確認する。独立点検対象。
      対象 web/src/components/{GraphEdges,GraphPlacementCanvas,LocalGraph,WorkspaceSession}.vue、web/tests/{graph-local,graph-links}.spec.ts、配布資産
      依存: T1, T2, T3, T4
      AC: AC1, AC2, AC3, AC4

- [x] T6。配送履歴購読の明示的な管理資格エラーを通常の購読不能と区別する。現在のグラフは閉じ、退役した購読の遅着では新しい画面を閉じない。単体と、物理WSを保ったChromiumのエラー注入で確認する。独立点検対象。
      対象 web/src/{graph-history,client}.ts、web/src/components/WorkspaceSession.vue、web/tests/{client.test.ts,graph-local.spec.ts}、配布資産
      依存: T5
      AC: AC3, AC4

- [x] T7。固定配布版で失敗した既存Chromium 3件の基準を、初回の自動配置後にブラウザーが受け取った確定改訂に合わせる。更新なし、線追加後一改訂、二回目の更新後さらに一改訂という検査を維持する。固定外部で全29シナリオを再実行する。
      対象 web/tests/graph-links.spec.ts、検証記録
      依存: T6
      AC: AC3, AC4

- [x] T8。最終独立レビューで見つかったAC4の検証不足を補う。元座標が同じまま所属を変更した応答と、別の実接続で枠の対象集合が増えた競合で再送が0回になることを、最新の座標とブラウザーの送信数から確認する。再送する場合は読戻しの実応答改訂を使うことを照合する。
      対象 web/tests/graph-links.spec.ts、検証記録
      依存: T7
      AC: AC3, AC4

- [x] T9。狭幅になる途中の旧SVGと切替後のカードが揃うまで端点の観測を繰り返す。待ち時間に固定値を加えず、両端点が実カードの境界にある条件を維持する。
      対象 web/tests/graph-links.spec.ts、検証記録
      依存: T8
      AC: AC4
