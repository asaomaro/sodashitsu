# 調査 · ローカルのグラフに連携線を描く

## A1 固定 TypeScript の連携線

固定 `176b20258b2082fa92b70abebc07e08e3023caef`。 `packages/client-core/src/graph/geometry.ts::rectCenter/borderPoint/edgeGeometry/parallelOffsets/edgeHead` と対応試験を確認した。矩形の縁をノードの中心に向かって求め、逆向きも同じペアとして並行線を14px単位で分ける。印は矩形が重なっても両中心が示す向きを保つ。形を作る計算も固定実装から持ち込める。

`packages/web/src/components/graph/GraphCanvas.vue` の `edges` は有効なペアを走査し、監督を監督役→配下に表示する。 `GraphEdge.vue` はトリガを実線と三角、監督を破線とひし形、承認の代理を点線と丸で識別し、停止を薄くする。出力の受け渡しと代理で返答を任せる場合は線を太くする。 `store/graph.ts::applyFired` と `GraphEdge.vue` は配送を受け取った時点から1.5秒間強調する。

## A2 現行 Vue と管理経路

`web/src/components/LocalGraph.vue` は既存のワークスペース・タブと端末ボタンをレスポンシブに並べる。 `WorkspaceSession.vue::refreshGraph/graphScope/graphLinkConnection` は同じローカル WebSocket の世代を検査し、既存ノードの選択から端末へ移動できる。 `GraphLinksPanel.vue` と `client.ts::graphLinkSettings` は公開・確定された線と停止を取得する。設定の取得が失敗した場合でも、既存 `graph_read` はノードを返す。グラフの開閉と更新、管理の確定後に線を読み直す経路を既存の接続に接続できる。

先に既存ノードと現在の線を表示する。自由配置、親子と線の連続通知は別の状態・画面の振る舞いを持つため、依存する採取と購読を個別に検証する。

## A3 描画と検証

現在 Vue のノード位置をDOMで得て、座標の元になるコンテナとの差を使う。サイズ変更とノードの入替で再計測し、レスポンシブの配置を踏襲する。線の印には固定版の計算を使う。線の後ろのペイン選択と通常入力、キーボードの移動、機器接続の既存の制限を経路のまま維持する。既存 Chromium spec の実サーバーから設定し、ブラウザーのパス・端点計算・停止と編集・閉じた接続の応答を確認できる。
