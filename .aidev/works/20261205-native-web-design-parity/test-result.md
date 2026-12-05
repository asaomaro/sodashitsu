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

## T2 候補型検査 v1（修正前の失敗記録）
`web-design-parity-candidate-web-v1` exit2/8.920秒、SHA d7b16addfe1ca527b708239c98f4d111faa9f0453fa25911b6a49b25877ccbd7。`vue-tsc --noEmit -p tsconfig.candidate.json` は adopted/packages/web/src/store/agentFork.ts:103,104 の TS2783（sourcePaneId/mineがspreadで上書き）2件で失敗。build段階へ未到達。元のsource apply(p)はcurを広げる前に同じ必須キーを書くため、型により重複が検出された。生ログを保存してから、spreadと明示値の順を整理する最小修正を依頼する。340単体PASSは全型検査PASSの意味ではない。

## T2 依存固定
`web-design-parity-candidate-deps-v1` exit0/1.913秒、SHA d78f4201d024595d7578208ad5b3411dfe56fcd1cc573418d0163249e2d23ffa。pnpm12.10.1 install --ignore-scripts --prefer-offline --no-frozen-lockfile、既存store/v11使用。必要ブラウザ依存と型を固定しweb/pnpm-lock.yaml更新。通常配布物は未変更。

## T2 backendの検証方針
metadataはコンパイル前静的点検を先行済み。server lib単体とsoda実行binaryを二重に全量コンパイルする代わりに、既存release targetでsodaを一度ビルドし、隔離した実HTTPの未認証/Bearer/正常cookie/失効/no-store/metadataを確認する。準備されたserver lib unitは未実行と区別する。Rust sourceはビルド完了まで固定、Web候補のみ別出力で並行できる。

## T2 backendビルドと実HTTP確認
`web-design-parity-backend-build-v1` exit0/156.994秒、SHA b09d91d4478c4a6da2441c6d98f9fa4ef7487ffa20fd2ddabccee203357e285c。所有4Rustファイルのscoped rustfmt check、既存release targetのsoda buildを一度実行。既存dead-code/deprecated警告あり、失敗なし。web/distは不変更。以前からの未完了TUIソースも依存として含まれる診断用ビルドで、全製品の配布候補として受入していない。

`web-design-parity-context-live-v1` exit0/10.284秒、SHA8391d2b0c6ee9af212ef325bfa7bdbf9cc1d97b817068a446b42775f222e9937。私有HOME/tmp/0700stateから実sodaをloopback ephemeral portで起動し、no-cookie401、正しいtokenのBearerでも401、normal cookie200、no-store、実OS/ホスト名/非負整数scrollback、HEAD200で空本文、logout後401を確認。token/cookie/hostname本文はログ出力せず、子serverを終了した。端末起動はなし。hostnameの失敗値/制御文字等を含む準備済みserver lib unitは今回未実行。

## T2中間状態
既存sourceの候補取込と認証/投影/描画の接続は未完成。新APIが動いたことをT2完了・既存Vue全体の同等性・画素一致とはしない。candidateは通常配布へ切替えず、既存default entry/distを維持。
