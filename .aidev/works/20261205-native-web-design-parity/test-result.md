# 検証記録（解析中、全機能/外観の受入ではない）

## 既存制御の限定単体
- TS固定HEAD: 176b20258b2082fa92b70abebc07e08e3023caef、read-only source。
- immutable log: `.git/aidev-notification-fixtures/local-work-inspection-primary/web-design-parity-source-controls-v1.log`、metadata同名json。
- command: 私有/tmp HOME/XDG/tmp下で Node26 + `node_modules/vitest/vitest.mjs run packages/web/src/theme/ThemeController.test.ts packages/web/src/mobile/useVisualViewport.test.ts packages/web/src/layout/tabReorder.test.ts packages/client-core/src/workspace/sidebarLayout.test.ts packages/client-core/src/workspace/workspaceGrouping.test.ts packages/client-core/src/keys/KeyRouter.test.ts --maxWorkers=2`。
- exit0、3.915秒、6files/172tests PASS（30+6+9+26+48+53）。Vite native configの将来変更について警告あり、失敗なし。
- 対象はテーマ適用/viewport高さ/タブ順計算/sidebar/grouping/key routingのみ。実ブラウザD&DやIME/タッチ/接続の結合、Rustとの接続同等性を証明したものではない。

## 要件独立点検
requirementsのみ、内部整合CHECK ok/FINDINGS0。CLIへreport後approve済み。researchはroot一次比較を継続中で未承認。採用実装切替/削除/外観の実装は未着手。

## 既存Vue sourceビルド（実現性確認）
immutable `web-design-parity-source-build-v1.log/json`、exit0、2.252秒、SHA a90acb9d4b6c3decede960b5b6ef05cba225e630e12b83c5c4febd66621f9ced。source176b2025のweb/client-core/protocolを直接Viteへ渡し、旧distはaliasで避けた。出力 `/tmp/soda-workspace-organization-source-build-v1-74bqh_tp/tmp/source-vue-build-EbsCcy`。TSサーバ/製品state/認証は使っていない。>500kB chunk警告のみ。型検査・nativeAPI接続・外観一致のPASSではない。

## sourceブラウザ起動fixture v1（失敗を修正前記録）
`web-design-parity-source-browser-v1` exit1/6.618秒、SHA7f66a2eba1091ef94bd70c2e1aabfc8fc76ffef2b0ebe7cbf64671d8fb5385cc。raw: `ExpectError: expect(locator).toBeVisible() failed; locator('.login-view'); element(s) not found; timeout5000ms`。私有static serverのroot `/` を資産root外として先に拒否し404を返していたfixtureの誤り。sourceアプリの不具合という根拠ではない。root処理をindex.htmlへ正規化した後に境界を検査するよう修正し、別labelで再確認する。

## 既存の機能別制御の限定単体
`web-design-parity-source-feature-controls-v1` exit0/4.054秒、SHA c968637e39b5fe1cadbcb8b48341aa9bc1258ea007fa5081a832dda533bb84c6。AskController14、ConversationWindow1、ExtensionApprovalDialog19、NotificationController110、DisplayController16、WorkspaceView2、UsageController6、計7files168件PASS。基盤側6files172件と重複なく計13files340件。既存実装の対象単体でありnative接続/全品質を保証しない。Vite configの将来変更警告のみ。

## sourceブラウザ起動fixture v2
root `/` のindex正規化だけ修正後、`web-design-parity-source-browser-v2` exit0/1.098秒、SHA0c40c59ac6c8cc6fdf90626eaf5b1a2683369eccaf1d9f86466a46a284fae41e。source-built Appが/api/session401を受け、実LoginViewをdesktop1280x900/mobile390x844で表示、pageerror0。静的loopbackで未認証を返すfixtureで、TSサーバ/実認証/PTYは不使用。画像とmetadata: `/tmp/soda-workspace-organization-source-browser-v2-gdf6tmpi/tmp/vue-source-browser-Yo0lxZ/`。rootがdesktop画像を目視した。native統合/両者の画素一致のPASSではない。
