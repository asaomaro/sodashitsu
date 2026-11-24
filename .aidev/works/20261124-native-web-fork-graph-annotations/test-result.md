# 試験結果 · Vueの連携グラフの分岐注記

- [x] AC1。元と子への方向、自由配置・狭い一覧、実キー移動とズーム、子の可視幅8〜16pxで短縮ID全体が表示されることを確認した。名前だけが省略された。高さだけの変更、ステータス行による上下位置の移動、元・子の実削除をそれぞれ観測した。初回の配置を保留している間に注記を取得し、子が後から表示された場合も描いた。
- [x] AC2。別画面の実分岐、確定改訂、先着する配置、同一改訂の読み戻しを確認した。正しい形式の旧データを保留して再送し、古い注記が描かれなかった。物理再接続後は新しい注記を描いてから旧ソケットの遅延イベントを渡した。実分岐の注記を手動更新と物理再接続後に実サーバーから再取得した。
- [x] AC3。編集中の線の下書き、フォーカス、既存の線、実PTYの配送と履歴、ペイン選択後の通常入力を確認した。注記が連携線の編集を発生させないこと、開いていない画面と別機器接続で照会しないことを確認した。
- [x] AC4。固定候補 `098a9313` の配布RustとVueを別の作業ツリーで起動し、実Chromium 25件とVitest 661件が通過した。同じRustサーバーに固定旧Vue `a8afac81` を読み込むと、実分岐後の破線の確認で失敗した。実装途中の候補で、高さ変更後の古い破線、横端でのIDのクリップ、画面上部の追加で残る古い破線も再現した。差分全体の独立最終再レビューの残指摘は0件。

固定配布 `/tmp/soda-fork-annotation-exact.lAPnGX/web-review-exact.log`、Vitest `/tmp/soda-web-fork-origin-final-vitest.log`、固定旧Vue `/tmp/soda-fork-annotation-exact.lAPnGX/web-legacy-no-annotations.log`。高さと横端の負例は `/tmp/soda-web-fork-origins-t3-resize-negative.log` と `/tmp/soda-web-fork-origins-t3-sliver-negative.log`。グラフ上部の負例は `/tmp/soda-web-fork-order-before-fix.log`。
