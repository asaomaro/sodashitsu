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

## T2候補型検査v2（修正前記録）
`web-design-parity-candidate-web-v2` exit2/11.190秒、SHA a96541a23cd9338e38dc286150b1133374967aae7e76828dbbd956e40bceaf7d。v1の重複キー2件は解消。未取得をunknownとして表す型拡張に伴い、15ファイル/32件の型エラー。agentのundefined、cols/rows/host等のnullが中心。失敗rawはimmutable logに保存。buildとunitは未到達、段階修正のためソース固定を解除する。

## T2候補v3の限定gate
`web-design-parity-candidate-web-v3` exit0/15.788秒、SHA a0eebb88bfa64918103d4dfe2c1452fab095f62318c24770439f3fddc4298d8d。candidate vue-tsc、Vite build、3files5unit PASS。font未解決警告を受け、固定sourceのfontとlicense類をpublicへ取り込んだ後のassets build（candidate-assets-v1）はexit0/2.254秒、SHA180d633a7dc164251ebcca263fa5bb619237822e0247708d8d9b0033a47e3d6a、font警告解消（chunk size警告は残る）。通常dist不変更、実PTY接続はまだ未確認。

## T2実ブラウザ診断v1（fixtureの失敗を先に記録）
`web-design-parity-candidate-browser-v1` exit1/0.396秒、SHA fe4c6af23158c1d2a8dc2941da424d2e3321749d1a6a9f95faac8f6eef686cee。raw `AssertionError: assert(token); actual undefined`。子のstdout readyとstderr token通知を異なるstreamで受けるfixtureが、stdout先着時にtokenを待たず検査した。ブラウザは未起動で、製品の不具合ではない。両通知を待つ修正をして別labelで再確認する。

## T2実ブラウザ診断v2（修正前記録）
`web-design-parity-candidate-browser-v2` exit1/10.525秒、SHA1ccf239822d2d3edff605522c6b1157ff4ddee17e9884a9b0c287fccf934a5c0。ready/token両通知を待った後、実normalログインは接続待ちのまま、`.app-shell` が8000ms以内に現れず。診断JSONにはpageerror0、native `/api/v1/ws` の再接続6回、未移設の `/api/login-settings` 呼出し1回が残った。画像/診断は私有 `/tmp/soda-workspace-organization-candidate-browser-v2-2cwuup0c/tmp/native-vue-candidate-NZQOo6`。T2は未受入、旧API呼出しとsnapshot/ready callbackの失敗を修正する。以降のfixture失敗はmatcherResultの入力値を生出力せず、Error.messageのみを出すようにする（診断用合成tokenもログへ持ち込まない）。

## T2候補ブラウザv3（fixture修正前）
`web-design-parity-candidate-browser-v3` exit1/9.373秒、SHA7e05495ee0505525ca8b76f791ef4a9d75ec8391f5c3e01fd7ab76bf014072f4。pageerrorなし、legacy HTTPなし。consoleではnative WebSocketがERR_BLOCKED_BY_LOCAL_NETWORK_ACCESS_CHECKSで拒否。Playwright route.fulfillでトップ文書を供給したfixtureのアドレス空間分類が疑われるため、製品投影ロジックを変更せず、実loopback HTTPで静的配信とAPI/WS中継を行うfixtureへ修正する。ブラウザ保護の無効化は行わない。

## T2候補ブラウザv4（観測fixture修正前）
`web-design-parity-candidate-browser-v4` exit1/10.026秒、SHAd76904d536a345c0eaa57d543ead717da95c7e296c1937c88c3e661dfbb01916。実loopback HTTP配信によりLNA拒否は解消し、正常ログインからapp-shellと端末textareaへ到達。sourceが有効化していないaccessibility-treeを待った試験の誤りで失敗。root目視では入力後も端末は空白のためPTY描画成功は未確認。ブラウザ自身のWS送受信と描画を観測するfixtureに改め、表示失敗の有無を切り分ける。

## T2候補ブラウザv5（観測fixture修正前）
`web-design-parity-candidate-browser-v5` exit1/9.424秒、SHAf88e90f0feb3936486b173160f6abc2040ea06e1bc9c074f2bcd6c6f9f7f4cc4。nativeはJSON terminal_begin/rows/commitでありbinary frameではないため、binary受信待ちはfixture誤り。ブラウザ自身のpane_subscribe→terminal_commit→pane_ackまで実測。初期paint完了前にキーを打つ競合も除くため、ブラウザが送るpane_ackを待ってから入力し、ブラウザのterminal_rowsにechoが届くことと画像を確認する。

## T2候補ブラウザv6（限定PASSと残課題）
`web-design-parity-candidate-browser-v6` exit0/1.745秒、SHAee6195ebeb7ce8e47ba5503f998e7c9b329abeea1cebab470829c05ec6f9b1d7。通常LoginViewからRust cookie認証、app-shell、ブラウザ自身のpane_subscribe/初回pane_ack後にキーボード入力、実catからterminal_rowsにNATIVE_VUE_ECHOが戻ることを確認。pageerror0/legacy HTTP0。rootはterminal-after-input.pngを目視し描画を確認したが、左端の文字が切れているため正しい表示は未受入。固定TS TerminalPane.vue:36/94/124はサイズ権限なし時に中央配置し、候補projectSessionが旧sizeOwnerClientIdをnullにしているため、その表示条件に入る。nativeにないowner IDを作らず、実native resizeと画面寸法制御の事実を結線する。再接続と選択はまだ未検証、T2未完了。

## T2寸法接続の型検査v4（修正前）
`web-design-parity-candidate-web-v4` exit2/9.727秒、SHA9c2571bb3a2833ad18d72199d092ccc6db1d47c7487f96f7a0eaf5a3b0f39ccc。native-main.ts257のactive &&式が空文字unionを作るためTS2339を3件検出。build/unit未実行。生ログ保存後、明示三項式への修正を依頼した。

## T2寸法接続の候補gate v5
`web-design-parity-candidate-web-v5` exit0/13.067秒、SHA0e03056cb2a35467447d2aa066522eb869a48850c304af2b4a888d799fae8cfa。candidate vue-tsc、Vite build、4files7unit PASS。通常production入口/dist不変更。

## T2候補ブラウザv7
`web-design-parity-candidate-browser-v7` exit0/3.354秒、SHA15829437b3056dc390cd2814b394a86e975e4848fea191ddc856403e009546ac。2つの実cat workspaceを隔離native serverに用意し、通常LoginViewでログイン。browserのpane_ackを待って入力→echo terminal_rows→同sequenceのpaint後ACK、UIのworkspace選択後の実pane_idへの入力、実resize200、proxyのWSだけ切断→別connection_idのwelcome→再paint/入力echoを確認。pageerror0/legacyHTTP0。rootはterminal-reconnected.pngを目視し文字先頭のclip解消を確認。sourceと同条件の全画面画素比較/全機能接続をPASSとしたものではない。配信は隔離loopback proxyで、sodaに埋め込む正式配布はT7/testに残る。T2 R1独立点検開始。

## T2 R1修正前のブラウザ負対照
`web-design-parity-candidate-browser-pre-r1` exit1/10.727秒、SHA6b4c15e72218a979cdf7a1b3069a3b35fb4dbae3e5f002be39fa64c7e1dde671。修正前build candidate-web-v5の同一配布物を使い、fixtureに実splitを追加。最初のpaneでSELECTED_VUE_ECHOの入力・受信後、同じtabの別paneをクリックしてaria-current=trueになってもSPLIT_FOCUS_ECHOのpane_inputが出ず、echo待ちで失敗。狙った入力所有更新不具合を検出。失敗生出力:
```text
Error: expect(received).toBeGreaterThan(expected)
Expected: > 0
Received:   0
Call Log:
- Timeout 8000ms exceeded while waiting on the predicate
```
非選択paneの後着paint/resizeは独立指摘と修正後試験で確認し、この負対照だけで両指摘の独立検出とはしない。

## T2 R1修正後の限定gate
`web-design-parity-candidate-web-v6` exit0/11.908秒、SHAb126f240a4fe8a3889a3c5bb7f9ba2048d1d7d94a69343cb870b553c6cf63e06。型/build/5files9unit PASS。`web-design-parity-candidate-browser-v8` exit0/3.811秒、SHA113223358a8fbb0800d67180b1355dd3b9ed8c21514e2ded666c9177701fa979。同じ2pane fixtureでフォーカス変更後SPLIT_FOCUS_ECHOの実入力/応答/paintACKと再接続を確認。旧候補失敗との正負が揃った。

## T2 R2負対照fixtureの取り違え
`web-design-parity-candidate-negative-r2` exit1/1.094秒、SHA1606a8a374bc7aadf18f29f72175e695e8a87092bdd36887a81279f05327cac7。差替え控えの取得時点が修正後で、同一修正済みソースを戻していたため試験はPASS、negative unexpectedly passedでfixture失敗。bytes/modeはfinallyで同一復元済み。不具合検出証拠には数えない。R2指摘時のframe有無判定を正確に再構成して取り直す。

## T2 R2負対照v2
`web-design-parity-candidate-negative-r2-v2` wrapper exit0/1.195秒、SHA8bf470868e58d738e393c0da1686cae90af0349955584b32bd4aec48899e1d15。修正前の判定条件だけを再構成したcompositionを一時適用し、単体は期待どおりexit1。同run再表示で4回目のcommitが欠ける失敗を確認。finallyで修正済みsourceのbytes/modeが同一に戻ったことを確認。失敗生出力:
```text
FAIL view-refresh.test.ts > view refresh wiring > commits an unchanged view after selection and after a pane first paints
AssertionError: expected "vi.fn()" to be called 4 times, but got 3 times
❯ view-refresh.test.ts:52:21
52| expect(request).toHaveBeenCalledTimes(4);
```

## T2 R2修正後gateと採用範囲
`web-design-parity-candidate-web-v7` exit0/13.923秒、SHA19b636c7e6a202d0b188683887e2ed3629cf9180d383830158fa1de73cf9cfa8。型/build/5files9unit PASS、同run再表示の回帰を含む。rootは採用treeを固定原典とbytes比較し453fileが無改変、20fileの変更とnative composition追加を確認。変更はunknown型、旧移行除去、current接続・描画・寸法境界等。全画面・mobile・各ツール接続はT3以降、正式Rust埋込配布と同条件画素比較はT7/testで残る。T2taskcheckは2round実施しR2の修正再点検をfresh finalへ明示継承。

## T2コミット前確認
`aidev verify --strict` PASS。差分whitespace検査は、無改変コピーのpaneName.ts/terminalHostKit.tsの末尾空行とfontの原文license末尾spaceを報告。出所を保持するため原典とlicenseは整形しない。旧workspace-organizationのCLI/TUI/Web未完了差分は保全し、client.tsはT2のauth/context/connection/resize追加だけをindexへ分離した。

## T3 launch protocol gate v1（修正前）
`web-design-parity-launch-protocol-v1` exit101/15.807秒、SHAa1ff86a9f63c8b6125e0b5f6233fd22fd3f2ebd2a751651cc4fb7c8c62a3b9e9。既存release target、protocol json機能だけをコンパイルして新DTO単体を実行。serdetagged unitvariantにunknownfieldが残っても受理するため失敗。server全面コンパイル前に検出し、empty structvariantへ直す。失敗生出力:
```text
thread 'terminal_launch::tests::validates_shape_and_bounds' panicked at crates/protocol/src/terminal_launch.rs:122:9:
assertion failed: Request::parse(br#"{"intent":{"kind":"create_workspace","x":1},"cwd":{"policy":"home"}}"#).is_none()
test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 187 filtered out
```
Home/Currentにも同じunknownfield拒否を追加して確認する。unused import等のowned警告も整理する。

## T3 launch protocol gate v2
`web-design-parity-launch-protocol-v2` exit0/15.414秒、SHAe5a6b414d6ba502e4f700ae2d2375a639c89723ff2d25701d6bc41c468c45015。unknown field、canonicalUUID、ratio/path/明示sourceとrun_idの欠落・nullを含む新DTOの1対象単体PASS。他protocol/全server単体を実行したものではない。静的点検と安価gateの修正を先行し、Rust製品sourceを固定して実binaryを一度release buildする。prepared server lib unitは未実行として区別し、3作成/認証/世代失効は隔離実HTTP/browserで確認する。

## T3実ビルドと候補gate
`web-design-parity-launch-backend-build-v1` exit0/150.715秒、SHA89db2278027c7fb1df9441c6ead338ec64ca43d71e1fd8e85e5844e2c33cdcb5。scopedrustfmt checkと既存targetのsoda release build PASS。既存警告のみ。`web-design-parity-launch-web-v1` exit0/18.359秒、SHA46aa5928facca94179fe2affba3905f993ecb4fdf71d54b6816463d125a0d5f1。candidate型/build/8files17unit PASS。

## T3 launch browser v1（fixture修正前）
`web-design-parity-launch-browser-v1` exit1/4.010秒、SHAb74a357a6cea483db00a09e2db2e7e09f4a807c6b9156cdb4a0e05165774b30b。responseイベント内のbody取得がNetwork.getResponseBody失敗となりunhandled rejectionで停止。製品PASS/FAILとは扱わず、イベントPromiseの失敗を捕捉して本来の診断へ回す。私有fixture serverが残っていないことをcmdline/exe一致で確認した。

## T3 launch browser v2
`web-design-parity-launch-browser-v2` exit0/4.008秒、SHAd9d2422935004223fd1c959071772f6b19ff39dc049aedccf6256430b7c71a4f。通常LoginViewで空stateへログインし、既存新規メニューからworkspace、新規タブ名LAUNCH_TAB、prefix+vでsplitを作成。各実catのechoをbrowser terminal_rowsとpaint ACKで確認。起動環境に明示SHELL=/bin/catを与え、server default cwd/shellで作成したことを保存stateとも照合。home指定と相対path→fallback、別run409、別ログインsessionのconnection ID401を実HTTPで確認。rootはthree-launches.pngを目視し、名前付きtabと分割2paneの双方に文字が描画されたことを確認。正式埋込配布/全機能/画素一致ではなくT3内の検証済み段階、T3は未完了。

## T3共用編成clientの採用gate
`web-design-parity-organization-core-v1` exit0/1.568秒、SHA2ab6bbf95d1c5acd10a3002faee103b55cd99d5666d30225399ba91f0923692d。既存停止中workのpublic organization validatorとclientを採用Vueの名前変更に流用するため、閉じた要求/返答/失敗分類の3単体とclient相関1単体だけ実行、4件PASS（client他180件skip）。新しい独自編成画面は採用せず、CLI/TUIとその画面WIPは未変更で保全する。T3は作成・選択・改名・tab閉じる等の候補段階のみをコミットし、設定/残認証/編成D&D/mobileと正式T3点検は未完了のまま継続する。

## T3編成型検査v1（修正前）
`web-design-parity-organization-web-v1` exit2/19.446秒、SHAbcb9064007b54fcd5964b401a12b8b769af2ddf89938f45a6f98c0fc76ea0c2d。native-operations.testの3fixtureに必須のunknown factsが足りずTS2352。null factsの共通fixtureを用いる修正を依頼し反映、build/unit未到達。

## T3設定protocolの安価gate
`web-design-parity-preferences-protocol-v1` exit0/25.044秒、SHAcd8e752b077a56e584438959514bb87ab88b8bf6acc341cdcfc036ff51a903c1。既存release targetで3対象単体PASS。closedField/opaqueValues・assistantテーマ・patch/reset・unknown/duplicate/budgetを確認。server保存単体と実WSは未実行。precompile別contextのstatic点検は実害確認指摘なし、正式T3taskcheckではない。

## T3編成候補と接続世代の負対照
`web-design-parity-organization-web-v2` exit0/16.344秒、SHAb3246369c8a200c11da973db45b0f3c52ecb91d67ac91705f8cb685d0d827372。型/build/8files20unit PASS。その後rootが直列待機中のintentの接続世代を確認し、enqueue時のconnectionを保持する修正と対象単体を追加した。
`web-design-parity-organization-negative-v1` wrapper exit0/6.068秒、SHAd95d161e52aa1c3bb0fd6c3279aa7d1b6765e62649b8a2fdb14c209765b2e5f8。旧直列queueだけに戻すと次の回帰が失敗し、finallyで修正済みbytes/modeの同一復元を確認。生出力:
```text
FAIL native-operations.test.ts > never sends an old queued edit after the connection changes
Error: Test timed out in 5000ms.
```
修正後の追加単体と共有prefs接続を含む次の限定gateは未実行。

## T8 数字だけのファイル名
原典と採用側fileLinks.tsの修正前bytes一致を確認。`web-design-parity-carryover-file-links-before` exit1/1.298秒、SHAfb6b10232aa18c9017302c7cb78ce58ecd6c0d9a1d66092181cd93c6d78c0e96。2件の生出力:
```text
expected [ 'dir/123' ] to deeply equal [ '/123', './123', 'dir/123' ]
expected [ [ 'src/main.ts', 22 ] ] to deeply equal [ [ './123', 10 ], [ 'src/main.ts', 22 ] ]
```
条件だけを修正した `web-design-parity-carryover-file-links-after` exit0/3.042秒、SHA2812ec33c26b4b7f6a2ba52e278d53a77236e12d1444989846418d7356bdfa77。同じ2件PASS。`1.2.3`除外を維持。

## T8 ブラウザ修正前の観測
dockDrag.ts/WorkspaceView.vue/ConversationWindow.vueが固定原典とbytes一致する状態で実施。`web-design-parity-carryover-browser-before` exit1/56.025秒、SHAde5b999b094ff04749ee82dfbbf222311d5342399740dd036d2671600d47b3ff。dragの生出力:
```text
Expected Array []
Received Array [ "keydown:a", "paste:", "keyup:Escape", "keyup:a" ]
```
会話窓の遅延フォーカス:
```text
Expected: "elsewhere"
Received: ""
```
残るファイル編集3件はgetByLabel('編集')に到達せずtimeout。fixtureがstore.forTabの初回代入式のraw参照を保持しており、選択変更をVueへ通知しなかった。製品の不具合検出には数えず、fixtureだけ直して再確認する。dragは実DOM伝播を観測するが、synthetic pointer/currentTargetなし、実PTY未接続という範囲を明示する。

## T8 有効なファイル編集baselineと修正後
`web-design-parity-carryover-browser-v2` exit1/7.876秒、SHA0b5f02d267c4ab3239c064a49b45fd914798c2af8e50ae19e423efeb29a4fe2e。fixtureのraw参照だけを直し、WorkspaceViewは原典とbytes一致を再確認。編集3件が操作へ到達して失敗した。生出力:
```text
Expected value: {"loaded": "original", "text": "my draft", "version": "v1"}
Received array: []
Expected length: 0
Received length: 1
Received array: [{"content":"changed","operation":"write","path":"a","version":"v1","workspaceId":"ws"}]
Expected length: 1
Received length: 2
```
同runの修正済dockと会話focus/通常close/opener/選択変更は4件PASS。Workspaceの成功後draft破棄、失敗時選択復元、IME/save単送信を直した `web-design-parity-carryover-browser-after` exit0/5.166秒、SHA8affcd78c5086ea79914e768aa8429f9bc6a55b7386e7def0c1c9160b23c92b7、同7件PASS。独立T8R1で保存と再読込の競合1件を検出し、追加限定回帰を準備中。

## T3共有設定frontend gate
`web-design-parity-preferences-web-v1` exit2/14.555秒、SHAe887801e30f7d65c7c688b47236bc4c3e7a6b6e8cc96cab39658f601cf097d49。WebValuesをRecordへ渡す型だけが不一致でbuild未到達。既存whitelistを保ちオブジェクト展開して渡す修正後、`web-design-parity-preferences-web-v2` exit0/15.492秒、SHA44e64b95b82e6ccd56729a97ef5e2d252a036d52ad5b625dc7ca73782f783b88。型/build/10files25unit PASS（Workspace最新編集の型/buildを保証するものではない）。`web-design-parity-preferences-theme-v1` exit0/1.473秒、SHA6d51e5fec76401c11892ce40b5778deed86029926205884d496d8dfa6a1e2558。native theme1件と既存renderer12件PASS、OSC色保持・palette適用・テーマ再描画でfocus_reportingを再送しないことを確認。

## T8 R1指摘の回帰と最終限定gate
`web-design-parity-carryover-save-race-before` exit1/4.795秒、SHA0d9a349c5505b4da1af00eef3afc20b403f09cc89a3edfff2125cdd18e079362。保存応答待ち中に同じファイルの「開く」を押す実操作でread要求が増えた。生出力:
```text
pending save excludes reread until the write settles
Expected: 1
Received: 2
expect(readsAfter).toBe(readsBefore);
```
保存所有フラグ中はreadを開始せず選択を戻す修正後、`web-design-parity-carryover-browser-final` exit0/17.624秒、SHA9a7fcf9328a18192538f4efc22a757b0ab263c7dd058c7b65e6b6e53478f315a。同8件PASS。独立T8R2は修正差分と影響のみCHECK ok/FINDINGS0。最新型検査とwork strict確認後T8をコミットする。実サーバへの全ツール接続はT5であり、このcomponent fixtureは旧Vue自体の制御回帰を検証する範囲。

T8最新型検査: `web-design-parity-carryover-type-final` exit0/38.933秒、SHAe2cdf514995c85a94a97c594139be4e554ab0425fa0d92cacedc6c85bb4acd85。最新Workspace修正と全candidateの型検査PASS。coverage strict13/13、verify strict PASS。

## T3 shared preferences 実binaryと対象保存単体
`web-design-parity-preferences-backend-build-v1` exit0/211.807秒、SHAd1678b3670730fa3e60db76b1fd30da8d57c4897c2a31c1b2aa03c9acd2ca1fc。変更した11Rustファイルのscopedfmt/checkと既存release soda build PASS。新しいtarget/debugは作らず、旧CLI/TUIの未完了WIPは保全。通常ブラウザの新management wrapperと共有設定worker/WSを含む。prepared server lib単体はこのbuildでは実行しておらず、対象だけの別gateへ進めた。

## T3 shared preferences browser v1/v2
`web-design-parity-preferences-browser-v1` exit1/7.367秒、SHA964c23762d0e920fb5d2a6bef4475a9d89ac4bcd21613efbefa7d8478052e535。fixture自身のraw WS3patchも同じ観測wireに含まれ、UI追加1要求を合計1件と誤判定（actual4）。UI操作前との差分で確認するfixtureへ直す。
`web-design-parity-preferences-browser-v2` exit1/2.202秒、SHAd18e23c96584f016d824438296ea20c9dcc47accf39d4ef51e99c2389c994687。保存/CAS/通知/reset/実disk/UI再読込の全assert後、設定画面が未接続agent_integration.statusを取得した未処理例外を検出。生出力:
```text
Error: page errors
+ [ 'Not connected to native operation: agent_integration.status' ]
- []
```
ActionDispatcherのrefreshで失敗を扱い、古いstatusを消してエラーを表示する修正。取得成功として捏造せず、agent連携APIの結線は後続に残す。

## T3 shared preferences browser v3
`web-design-parity-preferences-web-v3` exit0/4.646秒、SHA1ff88986c0ce976362edcd9e45aa7ae6118a6d280ec9d4e006cb962b3845c0c1で修正後candidate再build。
`web-design-parity-preferences-browser-v3` exit0/5.128秒、SHA500d53b9fb4eda0d500b63a2b5a0b3b7a0dacac4b15e4c1f65f334a19e881189。隔離native実serverと元LoginView/SettingsDialogで、空stateは無seed/ファイル非作成、2通常WSのCASとchanged、古いrevision/未知key拒否、UI様式の保存1要求と反映、resetとdisk読み戻し、browser再読込で保持を確認。management3入口は未ログイン401/別cookieのconnection401/connectionなし400/有効grantの不正要求400(no-store)。pageerror0/旧HTTP0。2WSは同じ通常cookieであり2独立sessionとは数えない。server再起動と全設定/UI全機能の受入、正式埋込配布は未実施。

## T3 shared preferences 保存・認証・HTTPの対象単体
`web-design-parity-preferences-server-unit-v1` exit0/346.303秒、SHA6a67a6a1950c300c682e1363db0526c2f089280c9de532584408f80972ce80af。既存release lib testを一度コンパイルし、対象4件だけ実行。空state/CAS/同値revision維持/watch/応答receiver破棄後の保存/logout失効/正常shutdown、壊れたdocument非上書きの2件、normal sessionからlocal-terminal leaseとrotation中を除く1件、実cookie/live WS grantを使うmanagement3入口の1件がPASS。後2filterは同じbinaryを再利用しcompile各0.24秒、全1584件の全面実行はしない。これでbackendの検証済み段階をcommitするがT3全体のtaskcheck/受入は後続。

## T3 close candidate gate v1
`web-design-parity-close-web-v1` exit0/19.923秒、SHAe43e38e33298cbc85d87b7bde8f20ed8efed267f3b2acdb2147350559f02079b。候補型/build/13files30unit PASS。
`web-design-parity-close-browser-v1` exit1/10.181秒、SHA5a66875ccbacdf2cb0456c0a6ee91b2204145db2522d344e97718f3e0d92958f。元画面でinspect→確認→確定してもpaneが減らず、expected2/received3。rootがPiniaによるpreparation/tokenのproxy化とWeakMap identity不一致を読み、UI境界でmarkRawにする修正。元画面の外観は変えず、一回限りcapabilityを維持。

## T3 close proxy 修正と負対照
`web-design-parity-close-web-v2` exit0/14.727秒、SHA94ec81a24bf84a73952723eb05b224da544ff55a68c2afcf09cd25163f01dbb1。型/build/関係4unit PASS、実Pinia経由の確認済み値を使う回帰を含む。
`web-design-parity-close-proxy-negative-v1` wrapper exit0/1.697秒、SHA7417fb3a918938656fea4b3f2dee27c322eea99a13542cf6f2b89e14d0f97cc9。markRawだけを戻すと同じ実Pinia回帰が失敗、finallyで修正済みbytes/modeを同一復元。生出力:
```text
FAIL native-management.test.ts > native close preparation > keeps the displayed workspace witness and sends it only once
Error: target_changed
❯ NativeManagement.commit native-management.ts:126:114
❯ native-management.test.ts:30:19
```
`web-design-parity-close-browser-v2` exit1/14.139秒、SHA2ed8d5831d358a2d1a925fadf75118f5a0f89fda7a2ff144b0d794a3443d4f86。pane/tab/workspaceのHTTP200closedを確認後、最後のpaneを閉じる前のready判定に過去pane_ackが混ざり早くキーを送ったfixture不備。alertdialog非表示でtimeout。後着の同pane paint ACKを待つようfixtureを修正し、製品は変更しない。

## T3 close browser v3
`web-design-parity-close-browser-v3` exit0/6.724秒、SHA47d146aa49a122b0da07fb3f7ff602c86dede2346230089eefe96ff5e0a44046。空の隔離実serverに3実catを起こし、元UIでpane/tab/workspace/最後のworkspaceをinspectした影響表示と確定で閉じ、cancelが消さないこと、最後は空state/端末0を確認。pageerror0/旧HTTP0。準備中の選択変更拒否、二重送信禁止、linked worktree拒否、不明paneの読取verifyは限定unitで確認。非表示対象・linked worktree一括closeは未接続、T3全体受入とはしない。原典にない実体の新管理画面を作らず既存ConfirmDialog内の必要な影響表示だけ増やす。

T3 shortcut整理: 元UIの直接close要求がなくなったため、native-connectionの旧tab.close→Edit.close_tab重複経路を廃止し、witnessなしの直接closeは拒否する。`web-design-parity-close-shortcut-v1` exit0/0.950秒、SHAbd87f8bb69e06c3b74779e3388bfe5bbac04f0e8ebad58b1f9270af4f55ff36f。関係する編成7unit PASS。新しい閉鎖UI/バックエンド再build/無関係な全面試験は増やさない。

## T3 u位置のWeb codec・投影（backend統合前）
`web-design-parity-organization-position-web-v1` exit1/0.596秒、SHA8063437f92d28d93902b8aeb4fdd688051110351d0165d5627bd6a501eab2b99。新fixtureのgroupUUIDが既存paneUUIDと衝突し既存validatorが拒否。fixtureIDを分離。
`web-design-parity-organization-position-web-v2` exit1/0.758秒、SHAe0c37c47f3ac368da5be1374547e381b81871df204b825ddb3493c96e5539752。既存object関数はoptional第3引数を持たず、位置を含むJSONが不正扱いとなった。既存の閉じたkeys検査に既知optional1項目だけを含めるよう修正。
`web-design-parity-organization-position-web-v3` exit0/0.598秒、SHA842c781aebe3918981c931b0ae5965e03d6e7dde6ff82ea1ece35ad900daf781。位置の省略/null/先頭/中間の投影と存在しないgroup/型の拒否、既存投影の2対象単体PASS。Rust新DTOの実binary/永続化統合と型gateは未実行。

## T3 pane D&D candidate
`web-design-parity-movement-web-v1` exit0/13.669秒、SHA4f5a6c07831df6e8e55c98826379b1782009bb528a5ab4f8d20bdeed0ad5aa89。型/build/対象17unit PASS（旧closeの共通screen抽出を含む）。
`web-design-parity-movement-browser-v1` exit0/8.823秒、SHAd6fe9237d744cff465790cd83b62441d781d72ee2f0a25c6d259bc749dc092a1。元PaneFrameの実pointer操作で、非選択sourceの縁drop、別tabへのdropとfollow、中央replaceのcancel/confirmを実serverへ接続。各段階で元source実PTYのechoとpaintを確認。pageerror0/旧HTTP0。非表示graph source/全mobileは未検証。rootが結果不明と前回verifyだけ完了の通知文言を区別するよう指示し反映、後続の組織型gateで確認。

## T3 組織の安価gateとコンパイル前点検
`web-design-parity-organization-cheap-v1` exit0/30.960秒、SHAbf889dcbdaf1b78d1ff0ccb1a875207ed8a167b64d6717048f584295e5e8e95f。scopedfmt、domain operations16件、protocol対象2件PASS。Git runtime部分は未コンパイル。別context静的点検のbranch未観測null should1件は、今回のitems契約で明示許可する未実装範囲として記録し、branchの表示を受入としない。
初回READYと行き違いに実装者がstrict cache分離を変更したため、domain/protocolは固定したまま停止を再確認し、修正差分を再点検。別contextからmust1件（strictのdirectory変更でlegacy graph cache/rank消去）。strict_directoryを分離し、旧graphの再試行条件への不要な変更も戻す。rootの差分読解と成功/失敗双方の回帰で検証し、独立fresh finalにも継承する。正式T3taskcheckの代わりとはしない。

## T3 組織server gateの早期コンパイル失敗
`web-design-parity-organization-server-gate-v1` exit101/16.876秒、SHA89632119841ac22d966e6512615ad2e4645d4ba30b92bb9d9ed373a82da19293。未完了TUI WIPのtarget型/表示にnullable ID追随漏れ、最適化・試験実行前に停止。rootがunknown保持型と表示だけ最小追随。
`web-design-parity-organization-server-gate-v2` exit101/5.627秒、SHAd02dd319f3b6dc02abd004b995bf704cd5dcb0fc05fbf60e80f3c2f5a6902bf4。rootの文字置換がnullableでない選択ID比較にも及んだため、該当1箇所を元に戻した。
`web-design-parity-organization-server-gate-v3` exit101/65.796秒、SHA5e8b4a29593b7159699bb5e8b94aa5e25f8452fd1b20863a14ef8361bdfdcc41。sha2のdigest返却型がLowerHexを実装しておらず、標準のbyte02x文字列化へ修正。いずれも未実行の試験をPASSと扱わない。
新文書の位置UUIDには既存と同じcanonical/non-nil検証を適用し、uppercase/braced/URNを公開・保存両parserで拒否する対象回帰も追加した。None/省略は通常の末尾設定として維持。現在v4を実行中。

## T3 組織Vue candidate
`web-design-parity-organization-items-web-v1` exit0/18.063秒、SHAe3e2c8774b1bdb7670f9d4d35326026257297919977c62a0f4c7bba8da1933ef。型/build/候補17件＋model5件PASS。実サーバーitemsは未確認。fixtureのraw group混在ケースを有効なdomain UUID/tab/paneと実形状main/linked Git factsへ整えた `web-design-parity-organization-fixture-v1` exit0/0.650秒、SHAad99afa848378160f6dba828916c8e12f29c804fddc09a2f62a65f9ef99bb7cb、同2件PASS。親/子のraw group一致を誤って必須にせず、原典placeItemsの先着区画とtop順を照合する。

## T3 組織server・元Sidebar実接続
`web-design-parity-organization-server-gate-v4` exit0/447.640秒、SHA9141b2cfb0e1ea7e8e54284e8725adf66a7f117a1e3de8a4f0482a3f0735be6b。canonical位置UUIDのdomain1件、graph_worktrees8件、実cookie/live grant/items/stale projectionのHTTP1件、release soda build PASS。strict_directory修正で既存graph cacheを保つ対象回帰を含む。正式T3taskcheckとfresh finalは未実施。
`web-design-parity-organization-items-browser-v1` exit1/25.845秒、SHA6dc679dcb30208e1d7d4ac5a6ea8d4eacbfb7234a9e7c8bb53020c6340bfa130。過去のpane_ackでfixtureが入力を早送りしたため、最新subscription以後のACKへ待機を限定。製品変更なし。
`web-design-parity-organization-items-browser-v2` exit0/7.172秒、SHA791cabb2d2f6a7fb8809d99e4455faa6aff7943440f779636cd5c44d81b7a427。元Sidebarからグループ作成・追加・解除、グループなしの位置、実pointer並べ替え、再読込保持、古いprojectionの409を確認。既存pane UUIDを保持、pageerror0/旧HTTP0。
`web-design-parity-organization-worktrees-browser-v1` exit1/6.762秒、SHA81225dc4f148dba75911cb59a1a04f741feee00cd410cbd67e9a49c1e15daa78。再読込直後の旧connection IDをfixtureが利用し401。新welcomeを待つfixture修正のみ。
`web-design-parity-organization-worktrees-browser-v2` exit0/8.218秒、SHA84de95aed78023dd3005f4de91a477ca8df1b1f39addd87ca564c674b5af29c5。同通常編成に加え、私有Gitの本体・linked worktreeを実terminal-launchで作り、項目2メンバー/本体判定、子からの端末入力、子からのグループ作成で両者が1回の編集で所属することを確認。sidebar-native-organization.pngをrootが目視し親子階層を確認したが、同条件原典の画素比較ではない。branchは未観測null。worktree一覧・作成・削除の専用導線、非表示対象操作、全設定・残認証・mobileは未完了。

## T3 mobile fit と scrollback 実効果
`web-design-parity-mobile-settings-web-v1` exit0/18.056秒、SHA31ad9d089fa24cf1bc5d3d6d784a9666bd5b3407756c570db9d716669508e45d。型/candidate build、candidate6件とheadless xterm14件PASS。元モバイルのfit OFF/ON要求とnative resizeが未接続、NativeDisplayが保存scrollbackを無視する2件を修正。表示用snapshotだけ履歴を制限しserver frameを変更せず、0行・後続フレームの位置を確認。
`web-design-parity-mobile-settings-negative-v1` wrapper exit0/2.299秒、SHA10a70e3a505373fc3f1b8424361098a8ed4cc1066987589b2d021b6542367bf1。修正対象だけHEADへ戻した場合の対象3件失敗を確認し、それぞれfinallyでbytes/mode同一復元。生出力:
```text
FAIL tests/terminal.test.ts > limits local history without changing native frames and keeps later rows aligned
AssertionError: expected 5000 to be 2 // Object.is equality
FAIL tests/terminal.test.ts > supports a local history limit of zero
AssertionError: expected 1 to be +0 // Object.is equality
FAIL native-connection.test.ts > native candidate connection > stops resizing while mobile fit is disabled and requests a fresh measurement when enabled
Error: Not connected to native operation: client.fit
```
同じ修正済みsourceで先のpositive20件を確認済。実mobile操作は別fixtureで進め、実機IME/スクロール未検証を完了と数えない。

`web-design-parity-mobile-settings-browser-v1` exit0/5.308秒、SHA1492994388a260ba7884537102de0e8d84547b6367a8fbf60ff5825dd61341ab。touch有効の隔離Chromiumで元MobileShell/ExtraKeysからTabと実PTY入力、fit OFF中のviewport変更でresizeなし、ONで再開、設定再表示保持、新pane、desktop復帰のresizeを確認。pageerror0/旧HTTP0。履歴上限の実描画は先のheadless xterm単体が証拠であり、このbrowserが内部行数まで検査したとは扱わない。物理IME/実機touchscrollは未検証。

`web-design-parity-mobile-settings-reconnect-web-v1` exit0/2.875秒、SHA0881ae844057192641f3f834c59274e0f6710e457c2486939a2a75bec3aeb6e9。接続を張り直しても同じTermEntryの上限を保持し、新しいentryだけ新設定を読む回帰を含む3件とcandidate build PASS。
`web-design-parity-scrollback-reconnect-negative-v1` wrapper exit0/0.643秒、SHAe276ab6fda9d4d03cc0ddb4534f88ee41b216344c98f4a2bf16b0224917f8340。entryの保持値を読まない修正前条件だけに戻して同じ回帰が失敗しfinallyでsource bytes/mode復元。生出力:
```text
FAIL native-terminal.test.ts > native terminal ownership > keeps each terminal entry’s history setting across a reconnect
AssertionError: expected [ 1000, 2000, 2000 ] to deeply equal [ 1000, 1000, 2000 ]
```
最後の変更は履歴設定のentry保持だけであり、同じmobile操作一式は再実行せず対象単体とbuildに限定。T3全体の独立点検・正式受入は未了。

## T3 追加認証のWeb結線gate
`web-design-parity-additional-auth-web-v1` exit0/15.890秒、SHA31c700e1a0dd192e192ae662e6f53fd78ff9f6d0a8b42784e5efe21be8001ced。型/candidate build、LoginResultとmobilefitを含む候補4件、Client対象file182件PASS。token/otp/totpの現行login送信と実status/RetryAfter保持、元LoginSettingsのv1操作/cancelと所有・表示期間のguardを追加。backendは同時実装中でありこのgateを実認証成功やT3受入とは数えない。

## T3 auth/worktree 安価gate
`web-design-parity-auth-worktree-cheap-v1` exit101/1.773秒、SHAded038d110a1fde461687b5afba455a785144c2014119cc67f5ab440359143e9。protocol standaloneの既定featureで、serdeを使う追加moduleが無条件公開されて失敗。worktree_managementと前段terminal_launch/web_preferencesへ既存と同じjson feature条件を付ける。通常runtimeはjson有効のためこの経路を見落としていた。
`web-design-parity-auth-worktree-cheap-v2` exit101/11.578秒、SHA8a371af56d215bcf2c60952844639dce601ad25ec7fdb062ed411e64aa21356c。既定protocol7件PASS後、新fixtureが未有効のUuid::new_v4を呼んでcompile停止。UUID生成依存を増やさず固定v4 fixtureへ修正。
`web-design-parity-auth-worktree-cheap-v3` exit0/33.794秒、SHAa1acd1f0a4f62e6aaf3ba1ad45197a6e5284e8010568b2081ecc5396ba0595c0。scopedfmt/check、既定protocol7件、新json DTO1件、auth-onlyの既存release lifecycle22件PASS。追加認証単体だけでなく、変更した共通セッション発行の保存/失効/応答破棄・reset・shutdownも既存試験で確認。runtime/TUIを含む巨大server libと実binaryはこの後に一度まとめて対象gateへ進める。

`web-design-parity-auth-worktree-server-gate-v1` exit101/70.281秒、SHA933f4316c9601cd692b59f39d082c51223577a2715accc6c33cd1b4baa9f3353。runtimeが保持するLoginAttemptsの可視範囲不足をコンパイルが検出、crate::runtimeまでの可視性へ限定拡張。未使用の新Inventory再exportも除去。試験実行前停止でありPASSとは数えない。

`web-design-parity-worktree-management-web-v1` exit0/38.982秒、SHAf2f19726ec7cadc471bc5c34ec0885b547d2db1eb9064bbb6ade2ed9b6c69c64。型/build、候補5件、worktree DTO/Client対象7件PASS。current connectionでlist/preview/create応答を照合し、unknownは再送しない。実checkoutから既存Vue操作の実通信はserver build後に実施、removeは未接続。

`web-design-parity-auth-worktree-server-gate-v2` exit101/324.791秒、SHA144e1ea764690be75dcffebab9908e395e406660f0937e3aa5afa815db863fae。runtimeを含むauth::対象はPASS（既存bridge/local-terminal/normal session失効を含む）。次のHTTP2件のうち1件失敗、LoginSettingsのissueに余分codeを付けても200(expected400)。serdeのtagged unit variantのため空struct variantへ変更。大コンパイルが成功したこととHTTP試験失敗を分離して記録する。
同時にroot静的点検でlogin_ownedの無制限spawn待機を発見。spawn前のtry_lock_ownedで競合を429にし、受理した処理が結果集計までguardを持つ最小修正。応答待ち取消後も枠が残り保存終了で解放される対象を追加。旧無界キューを維持せず、新registryも作らない。
`web-design-parity-worktree-server-existing-binary-v1` exit0/0.435秒、SHA9db563510712c184bf563d71d95eb9a2a953d46d2332a2d152a215503ddc608e。v2で作ったserver lib binaryを保存し、未変更worktree部分だけの4対象を実行。実HTTP grant/list/preview/既存branch作成、実Git unborn/linked一覧、forkの既存branch拒否維持・ref revision照合、parserがPASS。HTTP認証修正にはこのbinaryを正例として使わない。
`web-design-parity-auth-publication-negative-v1` wrapper exit0/9.601秒、SHA2347ea130e67fa9337bb0cedca9a6ac850e9f24babc9918f1f23061e808f1151。発行候補をsave前に公開する旧条件だけへ戻し、同回帰が失敗。finallyでworker bytes/mode復元、先に保存した同じ修正済みauth-only binary（SHAa7c35b29c290e7dde98119a98747404a75520043a95a51f84ea5f3624ade651c）で同じ回帰PASS。生出力:
```text
FAIL issue_storage_failure_never_publishes_new_session
assertion `left == right` failed
  left: 3
 right: 2
```
これは今回接続時に確認したRust側の保存前公開の欠陥であり、TS/Vueの不具合発見数へ加算しない。

## T3 実native binaryからの元Vue認証とworktree作成
v3はsoda buildを先に完了し、同sourceのHTTP対象lib再compile中に独立した私有fixtureでブラウザを検証。
`web-design-parity-additional-auth-browser-v1` exit0/19.708秒、SHA0fd8ac28bfcaf2039e34e7a88754e6c7973f45710f44a680d51927b221cb7ec0。元LoginSettingsでOTP発行、独立contextのLoginViewで成功と再使用拒否、TOTP登録のlocalSVG/取消/次stepログイン/削除を確認。登録処理の外部HTTP(S)要求0、pageerror0/旧HTTP0。秘密を診断出力へ含めないfixture。サーバ再起動replayは先のauth lifecycle対象試験が証拠であり、このbrowserで再起動はしていない。
`web-design-parity-worktree-management-browser-v1` exit0/18.464秒、SHA6434919c5ff4987ef4ae09c92043dea311b170ae3813f36df8cdb4f2a63354d1。元メニューとWorktreeCreateDialogからexisting/new branchを実Gitで作り、元workspace作成・実PTY echo・保存cwdを確認。removeは未完了。
`web-design-parity-worktree-rejection-browser-before-v1` exit1/29.552秒、SHA1b23e977b51d0e5a3d1b6d5530f17c142c03466d0f8ffd89015a2301d111e59d。root静的点検したnew worktree endpointのsanitize結線漏れを実HTTPで再現。stale revisionは409だが共通middlewareがtyped rejectionをgenericに変え、Clientが確定拒否を不明結果と扱ってしまう。生出力:
```text
Error: Expected values to be strictly deep-equal:
+ actual - expected
  {
+   error: {
+     code: 'invalid_request'
+   }
-   code: 'target_changed',
-   status: 'rejected'
  }
```
修正は既存pane_transferと同じ型付きFailure extension/sanitizeをworktreeへ追加し、共通middlewareへ登録する。現在大compile中のためsourceは変えず、次のRust変更へまとめる。正常作成のPASSだけでworktree段階を完了とはしない。

`web-design-parity-auth-worktree-server-gate-v3` exit0/579.880秒、SHA9b210a183c96041be0edc69c2c641d77eb3b99a031fe9be7b4cc0123f4f05e82。修正後soda release buildと認証HTTP3件PASS。実試験0.31秒、libの最適化compile6分27秒。strict body、通常owner/Origin/OTP単使用に加え、実StateFilesの保存待ちでHTTP waiterを取り消しても新規loginが429になり、受理保存終了後に枠が解放されることを確認。typed worktree error修正は別でありこのゲートに含めない。

## T3 worktreeエラー保持の修正後
`web-design-parity-worktree-error-build-v1` exit0/178.156秒、SHA3d6a50c24fece90f933dc56d29cd577591146a980c639bba43148b30954569a0。既存Failure extension/sanitizeの型付き経路を追加し、共通HTTP処理へ登録した実bin build PASS。
`web-design-parity-worktree-rejection-browser-after-v1` exit0/13.016秒、SHAe240c9fefc78fd8953c8cda6cac0e2a2b0030160b9dc61ccfcb5cbd26567461e。同じ実HTTP回帰でstale revisionの409と `{status:rejected,code:target_changed}` を確認。前の失敗と同fixtureであり、拒否を結果不明へ変えない。
`web-design-parity-worktree-origin-web-v1` exit0/58.962秒、SHA1130942473f4a8278a806ec44bc50177e77939814729f04d6a22ad5491229edc。型/build PASSだがrootのfilter名が一致せず183件すべてskip、unit PASSとは数えない。
`web-design-parity-worktree-origin-unit-v2` exit0/6.206秒、SHA9c77a003fd4602178eca2ce22d1c261cc9890e9d3470be6a11a8a9891534c246。正しい名前を指定した対象1件PASS、共通Origin/Host403を厳密な現在envelope照合でforbidden確定拒否として保持する。旧wireへのfallbackではない。
`web-design-parity-worktree-origin-negative-v1` wrapper exit0/1.868秒、SHA42fae2ba6241156ae2789a6102c2868dc7c01232210564dcf5b5cd535d1670fa。403分類だけを戻すと同回帰が失敗、finallyでClient bytes/mode同一復元。生出力:
```text
FAIL tests/client.test.ts > does not turn a malformed worktree create receipt into a definite failure
AssertionError: expected Error: worktree_outcome_unknown { …(1) } to match object { code: 'forbidden' }
```
当段階は追加認証とworktree一覧/作成を検証済みとしてcommitする。remove、関連workspace一括閉鎖・非表示対象、全設定/物理IME、正式T3taskcheck/全work final/配布切替は未完了。次のRust変更に必要なlib対象を集約し、当修正だけで6分のlib再compileを重複しない。


## T3 worktree削除・関連workspaceと端末入力の結線
`web-design-parity-worktree-close-cheap-v1` exit0/8.652秒、SHAdc760a602a77f8c6a26cc7e763a00f36d962f0d823bca5f31642b206374400c8。scopedfmtとdomain対象17件PASS。複数workspaceの閉鎖を一つのvalidated Changeとして扱い、残存focusとapp/view保護を確認。
`web-design-parity-worktree-close-server-gate-v1` exit101/597.126秒、SHAc2f8eb2750e398258bf3b300a2f5f412d77bfb1053f6a59c21b61572d34b4913。実soda buildは成功。server lib対象4件中2件PASS（置換identity・開始後の非空置換保護）、dirty/lockedの明示force後成功を求めた2件FAIL。wrapperはそこで停止し、後段のlinked対象は未実行。最後のlinkedを消すGitが空のcommon/worktreesを後処理で消す点を確認した。
`web-design-parity-remove-post-state-before-v1` exit0/1.947秒、SHA96697d8ff2bc4f495194817f93e31c0d8571d03c13f526f6fc9fda7b7be58ab8。失敗を期待した隔離実HTTPで503/outcome_unknown、対象checkoutなし・adminParentなし・commonありを実測。Git削除は成功しているが元のparent.verify_currentが結果を不明とした。修正は成功exitに加え、対象/管理dirの元FDがunlinkedであること、対象親/commonのidentity不変、adminParentは同identityまたは元FDのunlinked＋path欠落を要求する。renameを単なる欠落と扱わない。unsafe限定点検と当成功証拠の差分再点検は別contextで各CHECK ok/FINDINGS0、正式T3taskcheckではない。修正後Rust gateは進行中。

`web-design-parity-worktree-close-input-web-v1` exit2/13.122秒、SHA6d7a5400ca084c41798850651a52d0dab65ad09f4910ba8046d192cc85b88d4a。NativeFileInput/TerminalRegistryの相互参照に型注記不足、Purpose文字列型を型検査で検出し修正。後段未実行。
`web-design-parity-worktree-close-input-web-v2` exit0/84.107秒、SHA49fd0d86bf51e5f5e281b004d173a6f241983679e2a3512f576cd92e7bbe386d。型/candidate build、候補21件、Client184＋worktree codec3件PASS。
`web-design-parity-background-close-web-v1` exit0/20.117秒、SHA1aadf0a5ab9a476e6baa764fdef5972903b82c9d5077c29a7f0b2f2a4abf85b0。非選択close接続後の型/build、候補26件、pane-transfer/worktree codec7件PASS。close専用captureは実サーバscreenの厳密構造とrunを使用し、movementの独立した実run一致条件を維持。
`web-design-parity-background-close-browser-v1` exit0/6.531秒、SHA14f630d2b98b688cb0192eac6c852a9c4e73a6a3413d54c2da7457968f360a3f。元context menuで非選択tab/workspaceの取消と確定、選択維持、保存状態・残存実PTYの入力往復を確認。pageerror0/旧HTTP0。zoomで隠れたexact paneや非preferred停止paneは現行管理APIの制限を明示し、実行したとは数えない。

### mobile IME・historyと採用画像paste
before-v1はDOM insertTextのCR除去でhistory fixtureが不適切、before-v2はxterm6の未使用viewport.scrollTopを見た観測ミス。履歴を各行Enterで作り、実際のvertical scrollbar slider位置を観測するfixtureへ修正した。製品TouchScrollは変更しない。
`web-design-parity-mobile-typing-image-before-v3` exit1/24.892秒、SHA88dd2bed3dd42e996e11fd98bb5f5a0183711ad8a649ce6b838eea2a450e00d8。CDP composition/実PTYのかな入力、touchの実履歴スクロール、設定dialogの入力がPTYへ流れないことはPASS。その後の画像pasteでcurrent upload要求0のままtimeoutし、接続欠落を再現。
after-v1は実upload201まで進んだがPlaywrightのresponse body取得でfixtureが失敗。私有proxyで実upstreamの201 bodyを転送と同時に観測するよう修正し、mock応答は使わない。
`web-design-parity-mobile-typing-image-after-v2` exit0/6.619秒、SHA49e3df90db3262cbe6ae0dfcda6b28fa1a5f981bb2792070edf3e602d82a2860。同じ採用Vueから画像upload1回・実応答pathのPTY入力1回・後続キーより先のpath入力を確認し、先のIME/touchhistory/modal確認もPASS。CDP compositionと合成ClipboardEventの代表確認であり物理IME/OSclipboardの実機検証とは記載しない。端末filedrop/linkは別途確認中。

`web-design-parity-worktree-close-server-gate-v2` exit101/496.468秒、SHA3924bf8ffa7cacb3ee8c37137a96dfe51b93d7228c74284cbde77bf2b6142d89。修正済soda build、Git remove4件、worktree管理5件、linked app/view保護1件、同パス再作成metadata1件PASS。最後のlinked HTTP/caller取消1件はfixtureのreqwest生成時にrustls crypto provider未初期化でpanicし、要求前停止。既存HTTP fixtureと同じring provider明示初期化を追加、再compileは次のRust変更へまとめる。前11件のPASSと全gate失敗を区別する。
`web-design-parity-remove-post-state-after-v1` exit0/2.252秒、SHAae855b2ca1239fbd2629ec9ce439fba607aa0daf64f949f853bc84f600960977。beforeと同じ実HTTPで200/removed、target/adminParentなし/commonありを確認。実削除成功の誤分類を解消。
`web-design-parity-worktree-remove-linked-browser-v1` exit1/12.485秒、SHA1fafe5a6204b967652267622608f68b15b0915d8eff59b2afff72bc6be6be416。create dialogを開く前にtimeout。不要な同focus左clickの保存と観測競合が疑われるが未確定、後段を実行したとはしない。v2はexit1/56.871秒、SHAf88c264306e50a01f015db02539fbc5958cf7f53d605d3181cb88faacb63a4bb。実Git/create200・新workspace/pane表示まで成功しているがfixtureのPlaywright response.json取得失敗でlaunches配列が更新されずtimeout。実upstream bodyを中継proxyで観測して修正。
`web-design-parity-worktree-remove-linked-browser-v3` exit0/19.163秒、SHA053d8e263f9744b2133cf32ffc25f51b97a7099e1539de00cbe264584f308b7c。元dialogsで削除取消/clean削除/dirty明示force、同じ確認revisionの通常→force二回だけ、関連workspace閉鎖checkboxの既定OFFと取消、代表だけのclose_linked一回と同cwd非代表残存、最後の通常close→空stateを確認。pageerror0/旧HTTP0。サーバ受理後の待ち取消は上の未了HTTP対象が残るため、このbrowserをその代替証拠とはしない。

## T3 端末ファイルとテーマ設定の追加照合
`web-design-parity-file-link-browser-v6` exit0/3.813秒、SHA569cd047ac2eb07f54fe36bc595c7d7b762e1a3121edfefbd87fa17a80047423。採用Vueの実DataTransfer→dropped-file201を1回、保存bytes一致・PTYpath1回・後続キーより前を確認。元terminal linkのCtrlクリックからcurrent resolve200/prepare201/download200、ブラウザ保存内容一致を確認。Canvas描画のため座標は実frameのline keyと画面寸法から取り、存在しないDOM文字行を期待しない。先行file-link-v1はDOM行locatorの誤り、v2〜v4はfixtureのcwd/観測不備（v3は追加配列の宣言漏れ）、v5はprepare201を200と期待したfixtureミス。これらを製品修正件数へ加算しない。旧API HTTP0/pageerror0。
`web-design-parity-file-input-browser-v1/v2` はupload/bytes/orderまでPASS後、設定復帰後のinsertTextが届かずFAIL。v3はfixtureのCDP応答本文取得失敗で最初のlaunch観測停止、v4は安定proxyで物理PROBE到達を確認し入力全面停止ではないと切り分け。`web-design-parity-file-input-browser-v5` exit1/12.633秒、SHAa32456c5f449176c28081d8f15af308174891d2cf5b74b73d93111ef9068bdbe。settingsを開くsのkeydownが端末textarea、keyupはdialogbuttonへ届くことを実記録。復帰後の標準composition/commitで期待かな\rに対し実\rだけが送信。xterm6の失われたkeyupとcomposed input抑止の因果を調査し、端末由来settingsのみ実keyupで開く限定修正を準備。内部旗操作や偽modifierkeyup・全actionの遅延はしない。正例は修正後bundle/binaryで未実施。

`web-design-parity-theme-settings-web-v1` はheadlessとbrowserのITheme差を型検査が検出（selectionBackground）、widgetのbrowser型から試験するよう修正。v2 exit0/22.746秒、SHAe38d1e2543018e408cb69538f13e88371646f4d6fc3f39f617f32a69fb1011de。型/build、選択色保持・boot2件、既存terminal14件PASS。`web-design-parity-theme-boot-browser-v1` exit0/12.730秒、SHAa419154737e55939a83eac7a1e2201bf17d2c9de6904f66597f8c47854aacdb1。実Vite配信でmain moduleだけ停止し、native boot cacheが最初のDOMへ反映、OS light/darkと様式・button属性を確認。旧keyを読まず通常cacheだけ。
`web-design-parity-terminal-theme-web-v1` exit2/12.249秒、SHA8a44fdda77e26c32cd45254c110fd18cc71e58008e29aaefcf653f902ac85f85。frontend接続後に同一scopeのconnection変数重複を型検査が検出し1行除去。`web-design-parity-terminal-theme-unit-v1` exit0/2.306秒、SHA7a1d89e6957fcb8fa7df823bfab3872feb7e8805b39c3f391f6a62d622aaaec4。対象9件PASS、fit送信失敗→新接続成功で回復、旧接続の遅延応答ではresizeを解放しない。PTY実queryはbackend接続中であり未検証。
`web-design-parity-theme-selection-negative-v1` wrapper exit0/3.270秒、SHAeaee0c82f89e6cd81945c4216aaae56da291653b5e686b1ec615132f74ff877c。元theme保持をしない条件だけに戻すと同じ描画回帰がcursorAccent/selectionBackground/selectionForeground欠落で失敗しfinallyでsource bytes/mode復元（SHA d767cef41581363524a45ca5c689b5e24a8c799ff57fabdee17246b6a95863dc）。修正済の同回帰は先のv2/対象9件でPASS。

`web-design-parity-terminal-theme-settings-web-v3` exit0/19.517秒、SHAfb4959a2e25d53169929481b066c3833a68d84f07a04ead62a20b9dfd557c238。型/candidate build、theme/接続/実keyup guard14件、既存terminal14件PASS。新WSの実backendは実装中であり、このbuildから実PTYまで通ったとは数えない。端末settingsの停止paneでの利用を入力/resize権限で誤って塞がない代表を含む。

`web-design-parity-terminal-theme-server-check-v1` exit101/67.142秒、SHA639b384c7ff30b85de07a04ee64ccf84bfcaab010e4ff5406e8b1bcf5f1da425。scopedfmtとproduct lib型検査は通り、既存ownerテスト2箇所の追加Option引数不足を検出。通常非theme fixtureにNoneを足し、`web-design-parity-terminal-theme-server-check-v2` exit0/56.320秒、SHA6d026808258c9c6a16630f4da8c93ef3309ecb8f96cc87265da6c6543744f596。server libとtestsのrelease型検査PASS、実test実行やcodegen成功とは数えない。全Rustsourceを固定して実bin/lib対象gateへ進む。

`web-design-parity-settings-ime-browser-after-v1` exit0/12.716秒、SHA157d000d450296f97705c1630821d95f044f0c46b751993f29d7736cacc59bf0。修正後candidateと新sodaで実行。v5と同じprefix→settings→閉じる→かな合成/確定→Enterを通し、keydown/keyupがともに元textareaへ届き、その後のpane_inputは厳密に一回分のかな\r、実PTY echoも一致。設定のアクション文字は漏れない。既存filedrop保存bytes/パス1回/後続キー順もPASS。CDPによる合成確定の代表であり物理IME実機の代替とは書かない。修正前v5の\rのみから同じ失敗点を通過し、因果を確認した。

`web-design-parity-terminal-theme-browser-v1` exit1/3.815秒、SHA9f985455f0d4b2854d0b0e123f3fbc17681786ef141513293c2caa97fe4f4067。暗色の実OSC/明暗/セル寸法は成功、明色の照会が旧色で失敗。実wireを時系列で確認するとpref保存の確定・terminal_theme light送信/ACKより前にLIGHTプローブを送っていた。UIプレビューを保存・配色通知の完了と誤認したfixture不足であり、明色の実terminal_theme ACKを待ってから照会する。製品修正なし。
`web-design-parity-terminal-theme-browser-v2` exit0/14.091秒、SHAfc1cfaedc702dbc6e536ffe38fcc31ec07b55f2d19dff1f6cfac96589b1515fe。実元Settings→現在WS→Python raw PTYのOSC4/10/11/12、CSI ?996nと16tを暗色/明色/resize後で確認。VT応答は実PTYからJSONで出力し、採用ブラウザが受信するterminal_rowsで検査する。fixtureの直接socketやmock応答ではない。2接続間優先とfit/解除の残りは対象Rust試験が証拠となる予定で、その実行は進行中。

`web-design-parity-terminal-theme-server-gate-v1` exit0/560.708秒、SHAe2416190ca70337646935c6f1774b31f8eeaba899a13a95b67d873e91790f89b。soda実bin buildとserver libのtheme4件、前段でfixture初期化に失敗していたlinked HTTP/caller取消1件PASS。themeは固定shape、実normalWS、切断時退避、unsubscribe中の遅いresizeが優先を復活させず物理resize自体は受理所有で完了することを確認。lib再compile6分42秒。削除4件/管理5件/保護・metadata2件は前gate-v2の同機能sourceの証拠を使用し、同じ一式を重複しない。
Source公開とHub/ownerの共有経路にthemeを加えたため、影響する削除・閉鎖の代表browserを追加。`web-design-parity-worktree-remove-linked-theme-browser-v1` はremove/forceまで完了後、一覧の再表示・フォーカス復帰より先にEscapeを送ったfixtureが後段を妨げた。実dialog/listbox focusを待つようにしたv2 exit0/17.917秒、SHA9e09a269b4f02ce02818dacaf546e3e25166eebfd53dc4915ca0d3f3acc117ba。通常削除/明示force/一括close/非代表残存/最後の空stateの同代表が新binでもPASS。製品修正なし。
当段階は検証済みのRust backendと記録をcommitする。Web sourceは採用候補のmodes/images接続を継続中で別段階、T3チェック・正式taskcheck・配布切替・全work最終reviewは未了。backendは次の機能batchまで固定し、既存CLI/TUIの保全WIPはstageしない。

## T3 採用端末の入力モードと画像出力
`web-design-parity-terminal-modes-images-web-v1` は画像ownerのsnapshot参照とmock MouseBridgeの型不足で型検査停止。ownerに受理時snapshotを保持し、mouseの接点を必要なownsMouseEvent構造型へ限定。v2 exit0/20.540秒、SHA5ff31db0f70b6ba57d906c138c74d2a2735b8e28556170b07c55daeeb656a09e。型/build、候補41件、既存keyboard/clipboard-key/Client192件PASS。inline-paint.specはPlaywrightのためVitestからは除き、実画像fixtureで代表を確認する。
`web-design-parity-terminal-inline-browser-v1` exit0/5.969秒、SHAc8d4bae1ffa324a363873c4a952b6da15748372232cd8675f4a440acf3b9bc24。実PTYのiTerm2 PNG→inline_images購読→graphics commit→採用VueタイルとPNG画素・erase・後続入力を確認。raw image addonではなく既存TerminalImagesを実paint snapshotへ結ぶ。
`web-design-parity-terminal-modes-browser-v1` exit1/15.543秒、SHAb0a03145c3bb14c1804513fe81eaebf796270b6c322dec633d5128b3dad76d39。実PTYのKitty press/repeatは届くがreleaseが欠落。NativeDisplayの描画中にpaintedSnapshot()がnullになるため、driverが受理済み押下のreleaseを捨てていた。Clientのrun/接続資格はその間も有効。bridgeに最後に受理した実描画snapshotを保持し、entry/run/connection/visibleの失効は別に照合する。画像rAFはdisplayの完成snapshotで照合し、Client資格を緩めたりタイマーで入力を再送しない。
`web-design-parity-pending-modifier-image-negative-v1` exit1/0.803秒、SHA8524cb727c2c66fe2c770bd00293c8a204f0527b640695520fdd5bfb34f6be20。原典routerのone-shot Ctrlが適用済みでも元DOM eventは未修飾という回帰1件が失敗、他6件PASS。期待CSI118;5:1uに対し118;1:1u。画像初回fallbackに判定済み修飾を渡し、物理codeとrelease所有は実eventに維持する。one-shot後の通常repeatは送信できた場合だけreleaseを許可。
`web-design-parity-terminal-modes-images-web-v3` exit0/21.593秒、SHAb7baf58dc5e0e1aae142a151483ef613091f2b9d83831b5a0f5a6d88944a52ad。型/buildと変更した4file23件PASS。受理済paint中のrelease資格、失効時null、routerからの適用修飾、one-shot後の通常repeatを確認。重複filter引数は実行4file23件に正規化されており二重計上しない。
`web-design-parity-terminal-modes-browser-v2` exit0/7.437秒、SHA08836e3f027689496426dd0869245f03cc2887056d2c1206eddd237e858917bc。同fixtureでCSI97のpress/repeat/releaseの厳密一回分と実PTY入力、Kitty中の通常pasteがIMEに誤変換されないことを確認。
`web-design-parity-settings-ime-browser-after-v2` exit0/6.228秒、SHA7edff82f149a9b630396763f471fd2d5db3ca19eb496a6d3c979959b48243565。共有入力の変更後に、設定shortcut実keyup→元paneのかな確定一回・実PTYechoを再確認。
`web-design-parity-terminal-inline-browser-v2` exit0/6.128秒、SHA5ad4945ed7fe4940f8e1c1edfa7aa5e53c932aa5a5cd1c262908f32829e7dd23。accepted paint保持変更後もPNG画素・erase・後続入力を確認。
`web-design-parity-mobile-typing-image-after-v3` exit0/6.679秒、SHA6c9651afb6830e4ec601b195bc7e61b2d19e10150af19d33ea68cf4d0860af77。モバイル代表のIME/実historyスクロール/dialog入力隔離と画像upload1・path入力1・後続キー順が引き続きPASS。全キーモード/全ブラウザや物理IMEを確認したとは記載しない。
当段階は候補Vueの閉鎖/削除、入力/ファイル、テーマ・画像出力をcommitする。独自commandsはbackend・frontendとも未了、全設定の代表・正式T3taskcheck、全ACの正式smoke/配布切替/全画素比較と独立最終reviewは後続。親台帳の受入率・チェックは変更しない。

## T3 独自コマンドの実装と限定検証（進行中）
Web入力・画像段階は`89014fa7`としてcommitし、同名作業ブランチへpush済み。独自commandsの受入は未計上。
`web-design-parity-custom-commands-cheap-v1` exit101/85.224秒、ログSHA48ff6d682fd211dc1d33ac26031de14a086ca1cd7d8b9b25539aa150d0e2fed0。scoped整形とdomainの背景focus復帰1件PASS、server checkは新moduleのDefinition参照パス1件で失敗。rootがruntimeの絶対module参照へ修正。
`web-design-parity-custom-commands-cheap-v2` exit0/54.031秒、ログSHA36d9c8148b0aefffd730d78e8ae2b1a7a5439be1071cc9373640769d909d4650。修正module整形とserver lib/testsのrelease型検査PASS。実bin buildとcatalogue/popup/実WS対象試験はserver-gate-v1で実行中、ブラウザの3種類起動は未検証。

`web-design-parity-custom-commands-web-v1` exit2/17.396秒、SHA6caa618911b89084b893362a004ae6e5bc61e01eb34a63b69fd79d07c21aa99c。popup内部statusのpid欠落を型検査が検出。pid:nullを追加し、NativeDisplayが転送しないKitty入力は既存keyboard encoderへ結線、次paint中は直前の確定modeを維持するよう修正。
`web-design-parity-custom-commands-web-v2` exit0/33.223秒、SHA801f189792adeb7e711afa7f8943064c68ebc85b3b47c8a540262a67a1cd52d8。type/build、candidate10件・現行Client184件/keyboard7件PASS。
`web-design-parity-custom-commands-browser-v2` exit0/13.329秒、SHAf2c68a6395d5ea33b8eee7f1e9681aed384ad398ceb9a62f3016c369bcf07b79。既存KeySettings実割当からshell cwd marker一回、pane右split/zoom/実出力/終了復帰、popup ESC/Tab/prefixの実PTY入力と元paneへの漏れ無し、明示閉鎖/reap、即時exit/次の起動、不正catalogue reloadの別接続配信を確認。v1はBrowser.newPageの所有contextに2pageを作れないfixtureミスで要求前失敗。
`web-design-parity-custom-commands-browser-v3` exit0/12.370秒、SHA9cac5c90a2d88d4acc73a4a543fce2b52b4a3119600db13c2e8c3138cdfa4afa。前記操作に加え、実popup PTYでKitty全キー/イベントを有効にしpress/repeat/releaseの全バイトと通常text pasteを確認。
`web-design-parity-appearance-keys-browser-v7` exit0/38.605秒、SHAfb99431117500630bf8131687a76ea7429bd30552aea93aa345fb1e4eb4c4052。実設定から枠6px/隙間、tab下部常時表示/固定文字+実hostname、sidebar行追加保存/reloadと幅のbrowser固有分離、通常fieldのCtrl+A/capture中Esc、prefix変更/割当解除時split無し/既定復帰splitを確認。v1/v2は設定previewを含むframe数、v3は曖昧label、v4は閉じたdetails、v5は新pane確定前の設定キー（原因未確定）で失敗。実paint/選択を待つv6は末尾resetで既に開いたdetailsを閉じたfixtureミス。製品変更なしでv7PASS、これらを製品修正件数へ算入しない。
正式T3独立点検R1 findings2。起動待ちpopup closeの遅成功再close欠落と、メニュー/修飾pasteの非同期clipboard読取り前FIFO未予約を修正中。上のbrowser正例を競合修正の検証に代用しない。

`web-design-parity-custom-commands-server-gate-v1` exit0/802.656秒、SHA19d3072be12128e3297d0357a0250d787b1df9e7913c32d188d36ea7becff6bd。soda release build（3分13秒）とserver lib対象6件（compile10分04秒、試験0.78秒）PASS。catalogue全件拒否/本文非公開、popup ID一意・上限、実WSの別接続拒否/切断reap/購読前即時exit、shell/pane起動・復帰/旧revision拒否を確認。この実行には保存済の既存WIPが含まれ、正式なcommit済別worktree smokeの代わりにはしない。
`web-design-parity-popup-close-negative-v1` exit1/24.859秒、SHAfe9fba9d59f8fdb461f3e1cc1390c7df5ff9707b0d15352d880703a4fefe18e0。testだけ追加し、earlyclose拒否→遅成功でclose2回を期待したが1回で失敗。他4件PASS。
`web-design-parity-clipboard-order-negative-v1` exit1/21.851秒、SHA9eaf4c212bbe30f6f35f5f6e4b166b33555302b0a33bd7da10c0f14d49ff6e47。testだけ追加し、clipboard未読の間に入力なしを期待したがEnterが先行して失敗。
修正後`web-design-parity-custom-commands-web-v3` exit0/20.224秒、SHA99c1d53a106384c824b7cdfe3b83a77c79f66ffe6b8200a9051ae7752d808075。type/build、candidate21件・Client186件/keyboard7件PASS。上の2回帰、画像read/blur取消、長文分割と順序を含む。
T3 R2 findings1: 手動pasteの許可待ちにも既存画像ショートカット用2秒read期限が適用される回帰。最大2roundは増やさず、修正・限定回帰後の独立再確認をfresh finalへ継承する。

`web-design-parity-clipboard-permission-negative-v1` exit1/3.305秒、SHA45b175a944a5e5e018ed7ded6053f727be2a34450911946c883be3f715f01465。既存manualpaste APIだけを使い2150msの許可待ちで入力なしを期待したがEnterが先行、期限による欠落を再現。手動pasteだけwaitForPermissionでcutoffを外し、既定の画像shortcut2秒、取消と有界queueは保持。
`web-design-parity-custom-commands-web-v4` exit0/19.260秒、SHA3c07dcff8a87e940aceecbaa1b4b38edaad2f065d541de11da2f477c29ab176f。修正後type/build、candidate21件・Client187件/keyboard7件PASS。2150ms許可待ち、取消・順序を含む。
`web-design-parity-custom-commands-browser-v4` exit0/12.473秒、SHA85665a969ecbd457ee4704b71a2c025456c94b5477174f8d05fc46746f4130c7。最終候補bundleで3種類起動/復帰、popupキー・paste/閉鎖・終了・次起動、不正reload別接続を再確認PASS。遅延読取やearlyclose拒否の正例は上の対象unitに対応し、通常browserで競合を再現したとはしない。
T3は候補の限定範囲を完了。正式配布/別worktree smoke/全画像と実機の検証、およびT3 R2修正の独立再確認は後続T7/test/fresh finalへ継承。migrationの既受入率は変更しない。

## T4 予約の候補接続
固定TSの`ScheduleView.vue`のrefresh/edit/save/toggle/run/remove/lifecycleとnativeの既存`ScheduleController`/HTTP・watchをrootが直読し、画面を維持して結線。`web-design-parity-schedules-web-v1` exit0/17.654秒、SHAf1718c0e8547fe2e4c687eedd4e70eec8763a47f7c1fa7c89c79d05aff174e0e。type/build、候補adapter/connection8件・既存schedule5件PASS。
`web-design-parity-schedules-browser-v1` exit1/34.136秒、SHA715be00576f1db131dfccda92e16d6cf05c6c345ffeaa8245446a2accc0597de。label内のselect候補文字列を含む名前にexact一致を要求したfixtureミス。roleと名前prefixを指定し製品変更なし。`web-design-parity-schedules-browser-v2` exit0/5.993秒、SHAde5308aa7d25e6708b69fcc51085c2c9ebf580cfceb609b1a47c1257425780b1。既存予約画面でfuture once command作成/編集/有効切替、画面離脱unsubscribe、別browser編集→復帰反映、手動実行の実marker/履歴出力、削除後履歴残存を確認。結果は実loopback応答をproxyで観測しmockしない。
T4の一利用経路の中間実績でありT4完了/配布切替/全体受入率には加算しない。agent対象の投影・desktop reminder（別device権限）と、他T4利用単位の接続・正式taskcheckは継続。

## T4 グラフの既存画面接続（中間、受入率変更なし）
既存GraphCanvas/LinkPanelを使用。graph公開値にused/user_paused/limit_reachedを必須追加し、実効pausedとの整合をCLI/TUI/Webでも検査。内部reservationのslot/epochは公開しない。
- `web-design-parity-graph-runtime-cheap-v1` exit101/11.997秒。domain74件PASS、最後のcheckは誤ったpackage名で実行前拒否。訂正`graph-runtime-check-v1` exit0/16.872秒（SHA1fbd4bd4332f41f6b4a685410e0d22d0d7546af7dde291d1ce7bf1511d02b8af）でsodactl/TUI tests metadataを確認。
- `web-design-parity-graph-runtime-server-gate-v1` exit0/276.348秒（SHAefbb37e3d6f06525aaa676d38a7c7104759885b78e024023515f575900585180）：soda release build、CLI graph_reads9件/graph_control_cli4件、TUI graph forms15件PASS。保全WIPを含む作業treeビルドであり正式clean smokeではない。
- `web-design-parity-graph-web-v1` exit0/19.351秒。type/build、candidate9件、normal194件PASS。ただし指定したgraph-history.test.tsはこの時点で未作成のためhistory単体を通したとはしない。
- `web-design-parity-graph-browser-v1` exit0/24.278秒（SHAf192106ab4decf62826bfee8a5ad35bd9dc8269ecb2ba1c6740d60b49cacd12d）：通常pane2つの配置移動/保存復帰、線追加/編集/停止/再開/削除、全体空履歴、別接続からの反映を実browser DOM/送受信で確認。fixtureの要求名を現行graph_links_updateに訂正してから実行。agent配送/graph端末窓の証拠ではない。
- `web-design-parity-graph-read-negative-v1` exit1/3.565秒（SHAd1e2ee08a20c361bf38c948a3d88019fba0fe28709980b1714114a5850b810ae）。testだけ先行し、一致snapshot後も後続readに引きずられ未確定になる問題を確認。生出力：
```text
FAIL native-graph.test.ts > settles the first consistent read while a notification-triggered readback is still pending
AssertionError: expected false to be true
```
- 修正後`web-design-parity-graph-web-v2` exit0/26.190秒（SHAd90897257da9734ca2a104d4131ee076b73a9da6e0b2a9e3673203029f7e8d45）：type/build、candidate14件、normal196件PASS。初回read確定と保存後fresh read、hidden時native limit通知と旧接続lookup破棄、retireのtimer回収を含む。新しい直接history単体2件でglobal6400/6401・1線50/51・同時刻・逆順/不正ID/reasonも検証。
- 修正済候補`web-design-parity-graph-browser-v2` exit0/14.933秒（SHA76d85f5c1e22199094ae9d48084a11f90a9c0a2d61dd3100590ea8a49944e1b6）で上記配置/線/別接続を再確認。実limit配送によるoffscreen toastは未確認で単体証拠に限定する。
T4全体は未完了。entry切替、全画素比較、正式committed別worktree smoke、独立taskcheck/finalは後続のまま。

### T4 名前付きagentの連続起動
`probe-named-start-sequence.py` は既存smoke_cli_agent_start/owned serverを再利用、私有fake Codex/実bash2pane/同じWSを使う。書込み後のname bindingには実agents/observeを呼び、name_statusのBoundとactual UUIDを検証する。
- 最初のbefore-v1はobserve未実行のfixture不備で失敗、before-v2はargv log生成待ち不足で失敗（製品修正件数に加算しない）。before-v3 exit0でBound後capacityを確認。Pending保護も加えた最終`web-design-parity-named-start-sequence-before-v4` exit0/0.705秒（SHAa8d87972019fba3a298cbc0a8203aba1d34cd1f2d69e2734efa921a0102a51e9）は次の旧不具合を再現：
```text
PASS before: bound first named start; same-socket second start rejected capacity
```
- `web-design-parity-named-start-check-v1` exit0/66.113秒（SHA1f5fc402942b89f2df84f492ede0a0566faaed2e5164ebd6e1d240b9c824c269）。scoped rustfmt/checkとserver lib/testsのrelease metadata PASS。
- `web-design-parity-named-start-server-after-v1` exit0/163.538秒（SHAcbe9959f6532d99bb270317dc295785b30f7c257ca4e52545725856754a7a85c）。既存release sodaをbuildし同じprobeでPendingは拒否、両起動Bound/別operation UUID/argv各1回、先の名前first保持を確認：
```text
PASS after: pending rejected; both named starts bound on same socket; first name retained
```
ブラウザのAddPane結線はこの段階で未実装。正式T4taskcheckへ継承。

## T4 グラフからshell・名前付きagentを追加（中間）
rootは固定原典addPane.tsとGraphCanvasのフォーム/submit/retry、およびnative panes/agent_start・NameAttempt・WS category/NameLeaseを一次照合。既存画面/分割/CWDを維持し、入力前capacityと両段 untouched だけ元のbusy retryへ、起動・名前は実observeと同物理WS Boundで確定する。
- `web-design-parity-graph-supervision-negative-v1` exit1/1.954秒（SHA6d78477105a93d56d14a42e427c4ba5a2aa64812f87fa7e630e1ee89389df660）。開始済guardだけ外して元の再起動条件へ戻し、同じ利用操作で失敗。finallyでsource bytes/mode復元、復元SHA277d81be5e487d294b81552dec56925e395d2385e1f9181e51fcfecb0520e4eb。生出力：
```text
FAIL graph-add-agent.test.ts > retries only supervision after a confirmed start and does not start the agent twice
AssertionError: expected [ [ 'agent.start', …(1) ], …(1) ] to have a length of 1 but got 2
```
- `web-design-parity-conversation-decoder-v1` exit0/0.802秒（SHA63a47474ac798db9ce4ced491e897b87a235a38333780a0da5cb7009adf11554）：新本文decoder3件と既存tools3件PASS。現在のRust readerのbyte位置ID/UTF16本文上限/offsetごとのdigestも一次確認。まだ本文API/画面は未結線。
- `web-design-parity-graph-agent-web-v1` exit0/23.641秒（SHAd441512c0db004c98696f2f210c90bcb9c9298cb82d18da39c1b751400be4d50）：type/candidate build、candidate12件（Graph6/start4/addPane2）とnormal193件（Client187/本文3/tools3）PASS。stage receipt厳密相関/partial再送禁止/Bound必要/副作用前busyのみretryと、監督線retry時の起動1回を確認。
- `web-design-parity-graph-agent-browser-v1` exit0/25.156秒（SHA27cb3b8809939364301195dc22b46f61dd018ae0fe450808be9ce4b98da38c9b）。private実bash/fakeCodex/actual server＋候補assets、元Graphフォームからshellと名前first/secondの2agentを連続追加。実pane/nodeと選択、同WS receipt/Boundの別operation/agent UUID、actualobserveの名前/kind/id一致、argv log各1回を確認。private fixtureの生成Python/HTTPの二重escapeは実行前に修正しsyntax確認。graph端末窓・agentメタデータ描画・実商用CLI・監督線の実配送成功はこのfixtureの対象外。
正式T4taskcheck/配布切替と全体受入率は未変更。

## T4 要約設定の明示解除（Rust保存経路）
D29に従い明示settings:nullだけで解除し、保存UUIDrevisionは保持する。missing fieldは解除せず拒否、初回missing-file通常値と区別。既存atomic保存/grant/共有watchを利用し、nullから通知要約を有効化しない。
- `web-design-parity-summary-clear-check-v1` exit0/74.901秒（SHA047d56ae6dbdd0bfe3cba0b85d892b72335678fb864645feda46cfa69555fa55）。scopedfmt/checkとserver lib/tests metadata PASS。ただしprotocol試験はjson feature未指定で0件（7filtered）だったため試験成功と数えない。
- 訂正`web-design-parity-summary-clear-protocol-v2` exit0/164.181秒（SHA31fe945987aab717683872e09041d8cc4352d0ea304ccf273c61545eec7c0e08）。release/locked/json featureのagent_summary実4件PASS。経過には同じtargetのビルドロック待ちを含む。
- `web-design-parity-summary-clear-server-v1` exit0/168.897秒（SHA5026fe6c0c12fbc3c64e90c622c6eeb0f7d60d663b51777cf20ea03b2dcd016c）。既存release soda buildと私有2WS実probeで初期値/保存/明示解除/両接続の実通知とreadback/private diskのnull+版を確認。同stateでdaemon再起動後の解除状態と版保持、古い版とnull版の拒否、missing/unknown fieldの拒否、解除版からの再保存と別UUID・両通知を確認。
- serverlibの追加store/WS試験はmetadata確認済だが実binaryは今回は再codegenしておらず未実行。同じ操作の実2WS/restart証拠と区別し、正式workの対象suiteへ継承。
既存Vueの設定・会話・tools接続は実装中。配布入口/正式T4taskcheck/全体受入率は未変更。

## T4 会話・Tools・履歴・要約設定（候補チェックポイント）
対象HEAD84b1be1d上のowned差分。原典Vueと依存store/actions/clientをrootが照合し、既存画面をcurrent Client/controllerへ接続。private fixtureは実loopback応答を中継し、架空server応答は生成しない。ログは`.git/aidev-notification-fixtures/local-work-inspection-primary/`の各label.log。現release binに保全WIPを含むため正式なcommit済別worktree smokeとは区別する。

- `web-design-parity-summary-models-check-v1` exit101：protocol testのnew_v4が未有効featureに依存。fixture UUID定数だけ修正。`summary-models-check-v2` exit0/118.714秒 SHA87c39c11bdd5efa6d69753f05877dd1d30f111c88f604e76a3ad5e92ff0a6874：scopedfmt、release/locked/json実protocol5件、server lib/tests metadata PASS。
- `web-design-parity-summary-models-server-v1` exit0/296.401秒 SHAb029a4ae4acc40812e5b85997494cc7e41d6b2f9182baa5a8f9c225e86e3636d：soda buildとpaneなし実WS model-options、cache更新/明示refresh、strict拒否、512候補・800byteラベル・1MiB内を確認。actor拒否/cancelをこのprobeで確認したとはしない。serverlib新試験はmetadataのみ、実行は正式対象suiteへ。
- `web-design-parity-conversation-tools-web-v1` exit2：Copilot/Core、effort unionの型エラー3件。実decoder/narrowingで修正。v2 exit0/47.763秒 SHA3b8bb0e9bc77e53e08a9467fab5c7bb5dfa116ba166ac1a9e279ea0f2b49a203：type/build、candidate11件、normal198件（Client192/本文3/tools3）PASS。
- `web-design-parity-conversation-tools-browser-v1` exit0/30.661秒 SHA4a799f8cbd1a804d826493c4a82f4f595bbd448a2292b801751413c03b73af8b：実101user本文ページ/assistant、メモCRUD/saved_id/未保存close、ToDo0→1、report clear後draft保持/保存拒否。
- root点検で受理済メモのACK所有と退役report queueを修正。`web-design-parity-note-ack-negative-v1` exit1/67.649秒 SHA9c82a6e4b0573fde00589e8cdbe828d47406e4e540a8e75cbd58097e6fda948f：送信後も旧UIownerを条件にした修正前bundleで実保存成功ACK保留→source clear→ACK解放の同fixtureが意図通り失敗。
```
Locator: dialog セッションのメモ / region 結果不明の操作
Expected: 0
Received: 1
```
負対照後source bytes/mode復元 SHA f15ba305d33ac8fb11953d438bb78f0cf7fc6263f5abe5d711ac23b3e0133126。`conversation-tools-web-v3` exit0/18.795秒 SHA f29986815914b6628a27e7dce31dafadfeeaba6a3ec3e419da6e9d1578513ab9：変更2Sourceファイルtype/build。`conversation-tools-browser-v2` exit0/25.299秒 SHAefca5db365ec97081eb0398d8013aec52c936775c74bfae4cb0cc80cfdea2e8b：同拡張fixtureで旧成功ACKが不明を解除し、旧draft保持/新sourceへ誤適用なし/再送なし。従前basicもPASS。

### 履歴再開
`history-browser-v1`はfixtureのnested has locator不正でexit1、hasTextへ修正（製品変更なし）。v2 exit1/18.458秒 SHA8c373b464c2673530139286ccb0ab8f58e3f8c5f2641700e5d1fefeb74840b16：実resume/child/argv一回は成功したが同値Map更新でfresh-array watchが世代失効し画面復帰せず。個別getter修正後`history-web-v2` type/build PASS。browser-v3 exit1/18.132秒 SHA7a490a5c40d359aba4c563816a5b5683672eec25b6b6015d613ae8a524969613：native実childが新tabなのにsource tab一致を要求して待機。返却child/run/実tab検査へ修正。
- `web-design-parity-history-web-v3` exit0/20.335秒 SHAce8da85af875093583c0ee92f6a47d9370c716b1364bd5bf0f98a3fc6df740cd：type/build、履歴5unit PASS。
- `web-design-parity-history-browser-v4` exit0/7.110秒 SHA9036254bbb762e5dbd9830426e10e8fe81afbb88ed83560bb0a5efb6cd25b318：2session検索、query変更失効、一回agent_resume/別splitなし、新tab実childのUUID/run/argv、baseへ切替と実child入力応答PASS。

### 要約設定と実生成・取消
`summary-browser-v1` exit1：fixtureが以前のACKを拾い、同モデル再選択のeffort resetを見落とした。clear復元ケースを実DOMと対応ACKで確認するよう修正。v2 exit1：設定/生成1/更新2/再構築3までは成功、fixtureがCLI専用session UUID再利用を誤って要求。既存nativeは毎回fresh dedicated sessionで前回要約+新messagesを渡すため、その実契約へfixtureだけ修正。
- `web-design-parity-summary-browser-v3` exit0/19.445秒 SHAfcad8ae2acfcd0a5144617c724546119c053a61bf8ec952e99f58fd7a86cc280：実paneなしcatalog/種類/model/effort、別browser明示clear/復元/再読込保存、実CLIfixtureで生成/増分更新/再構築、source session非利用と実cwd、閉じる操作から同WS取消/owned親子process reap PASS。
- `web-design-parity-summary-queued-settings-v1` exit1/10.219秒 SHAb409c8026683251faa73cec2221f6aca77433088542895123ae4d8880419ec9a：実保存ACKを保留して連続入力すると、元Vue由来watchの同kind再取得でeffortが待たされtimeout再接続。期待socket1に対してsocket2。D34の個別getterへ修正。
- `web-design-parity-summary-watch-web-v1` exit0/13.717秒 SHA701085d4c9fb1b07a70714741edeab02dfa1cd5e287a274765ee36bc5f12679d：変更Sourceのtype/build PASS。
- `web-design-parity-summary-queued-settings-v2` exit0/3.642秒 SHA4587ab2f34a2a67bff26e8be9711f60478ec051f5886cb3c97b046f27c64c2f1：同保留ACK fixtureで同一physical socket、後続medium draft/期待revisionの実保存ACKと再読込medium保持PASS。

正式T4taskcheckは未開始。欠測AgentInfoを架空時刻/完了回/既読へ変換しない。残Agent表示/通知・グラフ端末窓/サブエージェント/利用状況/資源・agent予約対象を継続。正式入口/全画素/clean worktree smokeとfresh finalは後続、全体受入率は変更しない。

連続設定変更の修正前fixtureの生出力（上記summary-queued-settings-v1.log、socket番号のstrict比較）:
```
AssertionError [ERR_ASSERTION]: Expected values to be strictly equal:

2 !== 1

    at file:///workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/web-design-parity-primary/check-summary-queued-settings.mjs:66:104 {
  generatedMessage: true,
  code: 'ERR_ASSERTION',
  actual: 2,
  expected: 1,
  operator: 'strictEqual',
  diff: 'simple'
}
```

## T4 次の表示経路：core先行検証（未結線）
`web-design-parity-agent-display-core-v1` exit0/21.726秒 SHA54837fd305e06fe96975910bcab898a8399330c65386803cd03e67bb512508b7。HEAD30e87937上のagent-observation lib.rs/tracker.rsだけを固定し、scopedfmt/checkとrelease/lockedの同crate全lib70件PASS。追加display純粋1件はgrace/実epochのsince維持/confirmed working→idle一度/gap/wallclock後退を確認。既存実PTY/identityとgraph timeline試験もPASSだが、display seen範囲/graph削除後保持の追加試験はこの時点で未実行。runtime owner/WS/scheduler/既存Vueへの表示結線は未了、受入率は変えない。以後core編集を再開しており、正式candidateは後続gateで固定し直す。

## T4 グラフ端末窓（最初の実利用経路）
HEAD30e87937上のWeb6files差分、Rust binは前checkpointのまま。元GraphTerminalController/Window/Hostとnative Client/bridgeをrootが照合。既存UIを維持し、一つのClient.viewへbase/窓を合成、run/paint/ACKとFIFOを再利用する。最大3/別tab/再接続等の残代表をこの限定証拠に含めない。
- `web-design-parity-graph-terminal-web-v1` exit2/11.236秒 SHAf8c1b608748608beb3bd55a120afb5a4ec3389dd6155b295159fd2e0e68b6e52：新paintGraphPaneのsnapshot推論TS7022。v2 exit2/11.488秒 SHA97681d82017bb78ee64fa50c2696651647c194d3ff3e4921b962c21f7bcdb4d3：同名の既存handoverへ注釈を誤適用。rootが実場所を特定し、無関係変更を戻して正しい新methodへ実Snapshot型を明示。
- `web-design-parity-graph-terminal-web-v3` exit0/19.957秒 SHA72ec2055192a87fdca6f7d140cecb9b333a33f9e83f3f82791eef6a555cc75f3：type/build、candidate12件（connection7/bridge5）、normal208件（Client194/terminal14）PASS。非active pane再paint、遅paint/close失効、basecommit競合、resize直列収束を含む。
- `web-design-parity-graph-terminal-browser-v1` exit1/35.843秒 SHAc35903d24242046bb809fb0302f0b460485725f950179a9e2c5c79d6f1cba2df：A窓attached後、窓がBノードに重なり通常clickが遮られたfixture配置の失敗。root画像確認後、viewport1920x1080と実grip key操作で窓を縮小/移動。forceclick/DOMstyle操作や製品変更は行わない。
- `web-design-parity-graph-terminal-browser-v2` exit1/23.956秒 SHAc562fa2b43e2de408ef201ff339837bfb869e3cdf9d9cfe7ef3ee420d6e5d51b：2窓の実paint/ACK/pin/縮小移動、B/A実入力分離とclose/base DOMは成功、base復帰入力の末尾欠落で失敗。root実framesで同B run入力がBASE_RETURN_Oまで送られ、通常fitの再commitで後続が止まることを確認。新adapterのinput guardがfit用viewRevisionまで比較していた。
- `web-design-parity-graph-input-revision-before-v1` exit1/2.252秒 SHA4e40e23f90e72f35d50eb0fc1d63871eb536d0acf85fb3bcac05c0838992e457：testのみ追加し修正前1failed/7passed。狙った生出力:
```
FAIL native-connection.test.ts > native candidate connection > keeps queued input current across a same-pane base commit but fences graph ownership changes
AssertionError: expected false to be true // Object.is equality
- Expected
+ Received
- true
+ false
native-connection.test.ts:73:27
71| expect(baseGuard()).toBe(true);
72| await port.request('client.view', base);
73| expect(baseGuard()).toBe(true);
```
D37によりinputScopeをgraph mode/activeの実変更に限定。mode/activeを戻しても旧guardは復活しない。
- `web-design-parity-graph-terminal-web-v4` exit0/16.090秒 SHAb22152d25b87e7baf161e19b4569a6d73834683a231ce64d8f544211a1402944：変更adapter/testのtype/buildと8件PASS。未変更Client/terminal208件は繰り返さない。
- `web-design-parity-graph-terminal-browser-v3` exit0/9.459秒 SHA5fd8ce5764ae139966792ad236b001adf57e2559bf3559c80a39689391925c19：同v2 fixtureで2窓実paint/focus/入力先分離・close・base復帰後の入力応答PASS。旧pane.attach/attach_resize/detach送信なし、pageerrorなし。
候補の限定実績で、T4/正式配布/全体受入率は未変更。残代表と全AgentInfo/利用状況等、正式taskcheckとclean worktree smokeは継続。

## T4 グラフ端末窓の残代表（6bf00fdc候補bundle）
`web-design-parity-graph-terminal-lifecycle-v1` exit1/32.533秒 SHA8b354ae9d781229b39d21b71e5aecde5dc50df61b2489222978ffb897a010a05。4実paneから3窓pin/4つ目拒否、閉鎖後の別pane追加、所有proxyだけの切断から再接続と各窓ACK、base離脱後pin再開まで成功。右端に置いた窓を更に右へ拡大して寸法変更を待つfixtureが失敗。root画像で画面端clampを確認し、実gripのShiftArrowLeftで内側へ動かして実余白を確認するfixture修正のみ。
`web-design-parity-graph-terminal-lifecycle-v2` exit0/20.056秒 SHA0d53fa53ca56272f3523efff442873872d319d45d5618d13afc1645a2abf4632。同候補bundle/実serverで上記lifecycleと窓68x10→base45x55の実terminal_begin/同sequence ACKを確認PASS。別tab paneとhidden/遅延frame injectionは未検証、unitのlatepaint/closeと混同しない。正式T4taskcheck/配布切替は未了。

## T4 AgentInfo：Rust側の候補検証
`web-design-parity-agent-display-check-v1` exit101/109.618秒 SHA4a749906fb3102aebe50978947cff59407f2099fe87358fe8ed63900f48ead8c。scopedfmt/check、protocol/json実2件、agent-observation全lib実71件PASS。後段server lib/tests metadataでhubの全state immutable borrowとpending futureのmutable borrow競合、およびProtection::deadlineの新variant不足を検出。2箇所修正。
`web-design-parity-agent-display-check-v2` exit0/60.484秒 SHAc93493a3f43ee1c99b4a4a88afe8dccedc31c93e4f658121fb8a0d7762a789eb。修正2filesのscopedfmt/checkとserver lib/tests metadata PASS。新serverlib WS試験自体の実行とは数えない。
rootの境界照合でSource/read→connection→runの既存順と新display3箇所の逆順を修正。`web-design-parity-agent-display-server-v1` exit0/205.555秒 SHA1abcfb6a4b38fbb67c34669e22f04122ab0ff00aa5c1bcdb23ab14ac970c567b。scopedfmt、soda release build3分13秒と隔離実2WS/current Codex-shaped PTYでunknown/absent、grace後working→idle一度、同state since不変、完了回/共有seen、futureseq/旧run拒否、両scope解除と期限切れ後の基準再取得PASS。初期watchは合法なfresh captureが先行し得るためunknownだけを要求せず、古い期限切れ観測の再掲を禁止するfixtureにした。架空サーバ応答は使わない。
このproofはsinglepaneの表示状態と2管理接続。移動・multi-run/graphとの同時競合・切断後物理観測停止の検証は含まない。後から複数runのlock取得順を既存graphと同じrun UUID順へ修正しており、最終候補binの再buildは継続。Web表示結線は未検証でT4未完了、全体受入率変更なし。

最終run UUID順修正後`web-design-parity-agent-display-server-v2` exit0/160.982秒 SHAdcf166c6ac7411aad662f02c09d68e2712a2e74fbf1cc2989ebd23a2f3e181fd。修正WS moduleのscopedfmt/checkとsoda release再build PASS。単paneprobeを同一内容で繰り返さず、最終候補binはWeb実PTY結合へ使用する。

## T4 AgentInfo：Web候補検証（継続中）
`web-design-parity-agent-display-web-v1` exit2/48.290秒 SHAddf4f843b923c049fac9b231a39f5afd9b44386c0d1e9685991c888030a23a5d。agent表示DisplayTarget/displayTargetと既存表示面の同名importが衝突、およびobserved unionのnarrow不足。aliasと明示narrowで修正。root点検でcurrent workspace/run照合・既知停止が古いframeに隠されるreport capability・壁時計後退時の期限延長を追加修正し、実tuple/既存status優先/受領後最大5秒のmonotonic期限へ揃える。
`web-design-parity-agent-display-web-v2` exit0/56.229秒 SHA62c56c09fec9dc14294c7a360b6438b56f13ec2241731caf7a98500a137d5fca。type/build、candidate11件（projection3/operations8）、normal198件（codec3/Client195）PASS。strict全行相関、stale workspace/run/既知停止/背景実run、focus前固定tuple、時計後退と旧応答の対象を含む。
さらにroot点検で、freshness更新だけでも全paneを再投影する二乗の反映を抑制。実transportのfreshness/期限は更新し、workspace/run/status/agent表示fieldの意味的変更だけ既存Vueへ反映する。
`web-design-parity-agent-display-web-v3` exit0/21.461秒 SHA1134db95e08305d054c3acab3708de28e217daf1833176a508d55bffed7a6848。type/buildと変更codec比較4件PASS。未変更Client/projection試験は繰り返さない。実UI/PT Y/共有seenの候補結合はこの時点で未完了。

## T4 AgentInfo：実ブラウザ検証のfixture切り分け
最終Rust binとagent-display-web-v3候補bundleを固定し、私有PTYのClaude-shaped実プロセス/実hook/通常WSで検証。架空のサーバ応答は使わない。以下の修正はprivate fixtureのみ。
- browser-v2 exit1/23.314秒 SHA ccf553323b7ab15ea549783d0695e5a56b51726cba65b2d067ae33c7d7820f36：GUI入力とVT出力は成功。端末45→44行のfitで固定20行目のbusyだけが末尾24行の観測範囲外。実行時rowsから下端基準へ配置しSIGWINCH再描画。
- browser-v3 exit1/21.400秒 SHA ee2465f2eba4075b19feb5b55aa6a5fffd50cd0028f7220ad47b67c2e2a6346f：working wire/既存サイドバー表示成功。optionalなpane枠アイコンが既定で非表示のため、対象agentの実サイドバー行とpane statuslineを検証するよう修正。
- browser-v4 exit1/25.966秒 SHA ff76a237ca18395e9750c6f155421e504446a163de771439de732a251394f0f8：working wire/DOM成功。fixtureのcanonical echoでidle制御入力中のcomposerが崩れworking→unknown→idleとなり、完了回を増やさないnativeの正しい保護に該当。fixtureのECHO/ECHONLだけを抑制しfinally復元。
- browser-v5 exit1/6.193秒 SHA 20a5c2522b243c63175fb8b9ac1cca9545343f3d8bb035ff9274ad9957efadfc：actual agent display and seenの全assertion PASS後、所有proxyのteardown EPIPE。全run成功とは数えず、socketの切断cleanupを修正して最終確認する。

- `web-design-parity-agent-display-browser-v6` exit0/7.804秒 SHA ebad183cebccfbf024252d30324b151960365589a5eb3735a7f66ea9b49f46c6：同製品bin/bundleでactualClaude process/hook、primary GUI入力によるworking→idleと完了回、対象サイドバーの状態とpane statusline、同一workspace/pane/run/instance/completionへの実seen要求PASS。所有proxy/ブラウザ/サーバのcleanupも正常終了。補助WSは起動準備一括入力だけ、状態変更は通常GUI。named metadata、subagents、利用状況、multi-run競合/移動、切断後収集停止の証拠はこのrunに含まない。serverlibの新WS試験はmetadata検査のみであり未実行。T4未完了、配布入口/正式clean worktree smoke/fresh finalへ継承、受入率は据え置く。

## T4 利用状況のmetadata・失効検証（b2773ebd上の候補差分）
`web-design-parity-usage-metadata-v1` exit101/45.189秒 SHA a38aec0c3730ad2c0d4dd06306a2ea0e6044d81a153ced94c45c8318bf6323c4。owned scopedfmt/check、protocol/json 2件PASS、usage lib 91PASS/1FAIL（未変更ToDo置換試験）。`usage-todo-recheck-v1` exit0/0.204秒 SHA b8085f470d25152994be19d0a4e2751c5da582c8c6d64df0b3e0cfc902aab18b：同一試験exact単独PASS。`usage-metadata-v2` exit101/0.347秒 SHA aa2609ab8deac768bf43cb53c58a638382f8c3785b1e2afda0f78a2de6e6fe01：通常並列で同じ1件失敗。これらを全件成功とは数えない。
`usage-metadata-v3` exit0/75.525秒 SHA 8cf6e5ff55170b8e2ae82c20dbbfc5b65038cc11fb8c8ad526a8561cd41867b7：usage lib直列92件PASSとserver lib/tests metadata PASS。直列成功で問題を打切らず、D41の分岐を静的確認。
`web-design-parity-usage-todo-negative-v1` exit101/8.938秒 SHA f4090ffad54b0b1ef60019fef9a690a561f0bea57b686d9f9ce693b6addaf778。testのみ旧inodeを異なる長さへ変更するよう強め、製品修正前のexact1件で狙った失敗。生出力:
```
thread 'source::todos::file_tests::replacement_after_open_cannot_publish_the_old_record' (596436) panicked at crates/agent-usage/src/source/todos.rs:651:9:
assertion failed: failed
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
test source::todos::file_tests::replacement_after_open_cannot_publish_the_old_record ... FAILED
test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 91 filtered out; finished in 0.00s
```
同じtestを保持してToDoの早期return前だけ記録名を再確認する修正を適用。修正後通常並列92件と実bin buildはusage-server-v1で確認中。
`web-design-parity-usage-web-v1` exit0/29.130秒 SHA 288c65b18c5fd442ae9456a5f1248c9fcad2910f06d690541259f13c99b8bebb。type/build、native owner6件（source ABA/hidden/physicalconnection/1read/失敗回復/欠測投影）、strictdecoder3件と既存Client195件PASS。実ブラウザ/正式taskcheckはこの時点で未了。

`web-design-parity-usage-server-v1` exit0/207.297秒 SHA 11a7cd3cdc0d795deb2f48c3db2d86337f66719518f2dbbd99db43d37e702057。ToDo修正後scopedfmt/check、同じ強化testを含むusage lib通常並列92件PASS、soda release/locked build3分15秒PASS。未変更の他crate全件再試験はしない。server新libテスト実行とは区別する。
`web-design-parity-usage-web-v2` exit0/20.270秒 SHA 644d5e4d4ec4efba39249803fd1e21424d6e15425529ea45c5f644be3afb644a。元Vueのno-usage案内文を戻したtype/buildと追加Client試験1件PASS（他195件はskip、v1の成功を参照）。exact workspace/pane/run要求と、同physical socket内source失効後の遅い成功がstale_connectionとなることを確認。

## T4 利用状況：実ブラウザ
`web-design-parity-usage-browser-v1` exit1/38.401秒 SHA 5c312829b5d191ae29b7fbf23611bad16a1db40e95af733096d21bba23940d81。実recorded応答/既存dashboard total14/model/記録分/USD未取得表示とbase復帰はPASS。fixtureがpane枠の中央を右clickしcanvasに遮られたため、既存の実「利用状況（情報）」ボタンを通常clickする形へ修正。製品コード変更なし。
`web-design-parity-usage-browser-v2` exit0/4.693秒 SHA e8d517b74efca3cff9443bcedf2c32c66cf766331b2ae4e7551b9eee3653b0ff。同bin/bundleで本物の私有Claude記録からdashboard/pane情報の実token内訳7/2/5/total14/model/記録分/USD—、記録追記後10/6/7/total23、同runのreport clearで新sessionへの表示更新・旧数値退役・実not_recorded応答PASS。primary browser wire/DOMで判定、aux WSは実actor準備とclearのみ。hidden/no-dispatchとheld旧応答はこのbrowserには含まず、owner/Client単体の境界確認と区別する。Copilot/Codexは既存集計/対象unitの確認であり、今回のGUI証拠へ含めない。account/analytics/resources/遠隔・正式taskcheck/配布入口は未了、受入率据置き。

## T4 資源：coreとWebの先行確認（runtime未結線）
`web-design-parity-resources-protocol-v1` exit0/23.424秒 SHA 2de5ca6604731373bb96037247a64e1637e1edc0c55d97c86593c927cfe4afeb。core scopedfmtとprotocol/json対象実1件PASS。null/safe数値/NaN/最大256行/実reply budgetを確認。実OS採取・共有cache・WS/ブラウザ結合はこの時点で未了。
`web-design-parity-resources-web-v1` exit1/24.496秒 SHA d51b10ba419d6043d9cb5f00e57b753c25efe179ca6614251dcfa812cd666b2d。type/buildとClient197件PASS。resource-monitor.test.tsは通常configに採用protocolのruntime aliasが無くcollection失敗（0実行）。試験importのみin-tree formatter実ファイルへ修正。`resources-web-v2` exit0/0.596秒 SHA 5b9502cc5225de6d950c0b1633004f3c56a209bd2e1562f2b7af02c28f43d168：同製品候補で修正した対象2件PASS、未変更197件は繰返さない。nullable host値/実0とprocess CPU250%/不正shape/重複id等を確認。runtime/正式T4taskcheck・配布・実機は未検証。


## T4 資源：Linux実サーバー・既存画面の候補検証
対象は99a124e4上の資源差分。ログは`.git/aidev-notification-fixtures/local-work-inspection-primary/`の各label。既存release targetと同一最終候補bundleを使用。
- `web-design-parity-resources-web-v3` exit0/19.583秒 SHA56ae3beb46ba4bf2c6ea50a0d780d33defafb437bac09f87328f02a2b2563e0e。type/build、decoder4件PASS。backendと揃えたlabel UTF8 320bytes/80emoji、321bytes拒否、threads0・時刻0・warning上限を確認。Client197件はv1成功を参照。
- `web-design-parity-resources-check-v1` exit0/71.928秒 SHAfbb1f3b16834dc0ad9146ec8bdbcbcc4aebfffb370a5caf0191dffc5fde6fcdc。owned scopedfmt/checkとserver lib/tests metadata PASS。新server parser/topology/ancestry単体の実行とは数えない。
- `web-design-parity-resources-server-v1` exit1/174.095秒 SHAb6a77c812ca227bc620982110b98b6796e2ee30bd66e9aa6319f5a32e90d66b5。release/locked bin build成功後、fixtureが標準のinvalid_requestをinvalid_inputと誤期待して失敗。製品変更なし。
- `web-design-parity-resources-probe-v2` exit0/0.347秒 SHA8d003af03d08d970b4c55d948b8d3d834a05f6366f03bd0e32d167c1a5b9ec3e。同binで通常2WSの同時host/full要求と共有sample、full→host cache、実server/owned PTY PID・startticks・RSS、無関係なclient PIDの除外、close_pane後の行退役、shutdown0 PASS。共有はtimestampと静的cache/mutex照合でありsyscall回数計測ではない。
- `web-design-parity-resources-browser-v1` exit1/15.677秒 SHA2840e04f2e89967f49f7ecd94aba50bf67202bf9c408deaf3a275d553583e17d。実行/値/操作成功後、fixtureのinnerTextとtextContentの改行差で集計比較が失敗。captureをtextContentへ統一。`resources-browser-v2` exit0/14.631秒 SHA4bce99be33c1e088f7a382109d5157f74201fe3356c2d61dd5b0c0478473bc73。同製品でGUIから既存資源画面、実server/host/RSS、GUIで作成した実pane status.pidとの一致、絞り込み・sort前後の集計不変、pause後3.5秒取得停止、manual1回、離脱後3.5秒取得停止PASS。
- `web-design-parity-resources-footer-browser-v1` exit1/2.335秒 SHA03ab6f13ae39a774b29bd7c3e0a842560420ffc87faffd072b9b5662f6b7cd62。fixtureの「閉じる」が2buttonに一致。下部action buttonに限定し製品変更なし。`resources-footer-browser-v2` exit0/7.218秒 SHA507524cade5bcd38c3f5babb3da77e7c0ff4bcc90bfca9affb27834e930bb280。既存設定のGUIからフッターを表示、実system_resourcesのmemory/RSS/core表示、CPU初回nullから後続sample、資源一覧要求0、非表示後2.5秒取得停止PASS。
単一物理worker・有界cache/deadline・source/connection/run publish順は静的照合。actor、multi-run競合、in-flight shutdown、hidden/遅延応答、Windows/macOS/WSLホストとdesktop報告は今回の実証に含めない。apps_reported=falseは未取得であり0台ではない。全体T4/taskcheck/配布切替/正式clean worktree smoke/fresh finalは未了。T4チェックと全体受入率は据え置く。


## T4 fork：先行検査と実競合の発見
`web-design-parity-fork-check-v1` exit0/67.585秒 SHA7254f6a897aa640b706e73486fe05f9b3c2e0ec4281b18a5b094834d38604b64：fork3files scopedfmt/checkとserver lib/tests metadata PASS。準備した新Rustunitの実行とは数えない。
`web-design-parity-fork-server-v1` exit0/209.631秒 SHA094952beb9b1286f957f12f756955abb63ea1f955555859de2874d5ce3f9052d：soda release/locked build PASS（subagent時刻変更前）。
`web-design-parity-fork-web-v1` exit2/21.801秒 SHA58875c32158edd61d6ce1cf5b0c5a0a7c3ac7b1962fafb8460319c09f8b3adde：checkout結果unionのreason絞込み不足。`in`で修正。`fork-web-v2` exit0/47.067秒 SHAa2b7896b119d1a858c3616516241b5f06253bbe80aa90a1274c3a75fc1f6a510：type/build、native fork owner4件、Client fork該当4件PASS（193skip）。
`web-design-parity-fork-browser-v1` exit1/27.731秒 SHA0ccb018a79a56d1a47ff9d59f227458fc2beb39781dd7b316e82f91f0f2f8e85：通常GUIでforkダイアログを開くがpreview全15要求がcapacityとなり確認画面に到達せず。一次wire診断とRust静的照合で、単一paneの表示観測250ms周期が同runの観測開始250ms間隔を使い続ける競合を検出。fixtureのunwatch等で回避せずHubの周期を修正する。失敗binは私有soda-fork-before-fairnessへ保持。fork GUIはこの時点で未受入。


## T4 fork・稼働中の子：修正後の候補検証
`web-design-parity-fork-subagent-check-v2` exit0/108.407秒 SHAfeaecb6f7a5b1ac01d858265d95efec1a095ae3b72a90b5b827daeabaf858953：owned scopedfmt/check、protocol/json lib200件PASS（初回受領時刻、重複保持、親変更、hook追加field拒否を含む）、server lib/tests metadata PASS。server新テスト自体は未実行。`fork-server-v2` exit0/208.824秒 SHAfb4d46b6892d356eeeaab2e537e9a49aa6224d22f97477239024418928edf06d：schedulerと子受領時刻を含むrelease/locked build PASS。修正前binのSHAは0325d3cb7b83e0aad43fd57239de0cf713aeb8f6227d50d01802f94617bc3497。
`web-design-parity-fork-web-v3` exit0/22.495秒 SHAb77e06e2c9edbce9c7897cbecdd5991ab11103be7407073457bd4230e6dea8cf：native通知の実文言をtoastへ付加したtype/build・owner5件PASS（失われた開始応答の再送なしを含む）。Client fork4件はv2成功を参照。
`web-design-parity-fork-browser-v2` exit1/15.670秒 SHA0a0f62d187b8d86e170417511be850fa5f7740a1f4d7d72ffd47cd0a120568ce：新binでは実preview availableまで進行。確定ボタンが永久disabledとなるVue computedを検出。plain owner=nullで初回短絡しreactive依存0となるため、ownerをshallowRefへ修正。空の見出しは実UUID先頭8文字を表示。
`web-design-parity-fork-subagents-web-v4` exit0/15.751秒 SHA2e4e81659dc8fd54b3b00d65ecf41f3e10415918f43c9f47733f1c6e940e9642：最終type/build・fork owner5/child owner1/child decoder3件PASS。UTF8 kind64/65byte、既知の親退役後の遅い応答、単一物理読取を確認。子本文・終了履歴・子別usageは接続済みと数えない。
`web-design-parity-fork-browser-v3` exit0/9.025秒 SHA0ef1041f1c0ebbbf984946a53e591167f59499c63aa02bf593bd06927173c5ae：同じ私有fixtureで表示watchを維持し、preview/確定からstart1回、実child tuple・argv/cwd、dialog閉鎖後status、実子選択/ACK/通常入力往復PASS。v1/v2の狙った失敗に対する修正後正例。子自動命名・他providerGUI・失われたreceiptの実proxy注入は未検証。
`web-design-parity-fork-worktree-browser-v1` exit0/13.098秒 SHA0e0f580953c2af4aafdc9e15e37c14bb9ceaf265613c249abba00ae4a46ee6b5：実私有Gitで既存branch拒否・dirty警告・実preview path/notice可否、新branchへの起動1回・元dirty保持/新checkout内容、閉鎖後status、実workspace/child選択と通常入力PASS。noticeは明示off。実notice送信とunsafe-path GUI、Codex GUI等はこの証拠へ含めない。
`web-design-parity-subagents-browser-v1` exit1/26.896秒 SHAbcfbabd21d36b73321f81ff1686be8ee63020acb9ba926bc0f17bcf0953c574e：実child1件/受領時刻/wire/Sidebar表示は成功。fixtureが情報窓を開いた後に外の端末を押して窓を閉じ、存在しない情報欄を待つ失敗。通常GUIで端末操作後に情報を開き直すfixture修正のみ。

`web-design-parity-subagents-browser-v2` exit1/40.922秒 SHA5e7315626a700d1636af9e3e61000f51fdc0590c71d7abf7e23f4b5700dbe433：実2子・kind更新時の初回時刻保持・個別Stop・known0とSidebar/情報表示はPASS。最後のclearは入力文字だけ送られEnterの物理送信前に情報を開いて入力資格を退役させたため、親切替待ちが失敗。fixtureはEnterのprimary WS送信/応答を待ってから情報を開く形へ変更。製品は同じbin/bundleを保持。
`web-design-parity-subagents-browser-v3` exit0/16.181秒 SHA7e21c5c3afa4bcee16089044a96e68b7b6fd517e763ad3c68a9d4c1ac67d0239：同製品で上記全操作と同run親clear後の実unreported・情報の新sessionと件数—・旧子行退役PASS。64/256容量はprotocol unit/server metadataの範囲であり、このGUIは2子。hidden/切断・多親競合、正式子本文/履歴/個別usage/送信、他provider等は含めない。正式T4taskcheck・配布入口切替・clean worktree smoke・fresh finalは未了。T4チェック/全体受入率は据置き。


## T4 エージェント対象の予約（13ef1598、製品変更なし）
rootが原典ScheduleViewの対象/保存/実行導線とcurrent NativeSchedules/fromView・schedulerのPromptScopeを照合。
`web-design-parity-agent-schedule-browser-v1` exit1/3.995秒 SHAa458b07f1599d689ef17609cd0f059fb4bd3f27fe882b085919cd6789822db38：実agent対象job登録と一覧表示は成功。fixtureが作成receipt{id,revision}をdraftと誤読。primary browserの続くGET document.jobs[].draftで確認する形へ修正。
`agent-schedule-browser-v2` exit1/33.883秒 SHA7506bbb338843a1b89db21b5ae99102335ea85261475bc855ef1c0bbdad4cdd6：登録/手動実行は成功、配送は正式な入力待ち報告のないfixtureを拒否しfailed。SessionStartと見た目のidleだけではPromptReadinessのcandidateを満たさない。私有actorから既存CLIで実Notification/idle_promptを送るfixture修正のみ。製品の送信保護は維持。
`web-design-parity-agent-schedule-browser-v3` exit0/5.092秒 SHA8b84c7598c5e686bfc3b36fd6ff197ded7b5937640c6c93ffe0424c06345fbd5：既存GUIで実pane UUIDへ未来once/指示を登録、手動実行1回、実sent履歴、実raw PTYの完全な指示bytes1回、同run維持、base復帰後の受信描画PASS。異なるrunへの送信拒否・実provider動作・desktop reminderはこのGUI証拠に含めない。T4の全体完了/配布・正式taskcheckと混同しない。


## T4 子会話本文・表示名の限定検証（作業中）
原典の子本文整形/窓/storeとnative Record/Brokerをrootが一次照合。`web-design-parity-child-core-v1` exit0/38.061秒 SHAe4cf83e8573c0ce8825cf589b05850eb9320c8a39626bb24051f5f00aec01a3d：protocol/json2件・source4件PASS。この後選択UUIDでcursorをsaltする実装を追加。
`web-design-parity-child-check-v2` exit0/110.453秒 SHA8ad74536409580bbfcefabac9591366964cc27363004fdd94ce0a6aca66b1b08：salt跨ぎを同じsource試験内で確認した4件PASS、server/CLIのtests metadata・対象fmt検査PASS。追加server/Namesテストの実行済とは数えない。
`child-web-v1` exit2/27.480秒 SHA fef7a8629b9688b7a0b922a4e0adf231921fe07da39ea324d15118fb3fb2ced6：live専用枝のhistorical参照とawait後のprops可視性の型検査失敗。到達不能参照を除き、可視性を関数で再評価した。
`web-design-parity-child-web-v2` exit0/29.614秒 SHAfb4df2efa194b8233fe55eec43b3f2f9cad375e08bf09ce733e35ad0a841d62a：候補Vue型/build、選択所有/active投影9件、child/active decoderとClient計202件PASS。履歴/個別usage/送信は既存DOMを保持し未実装能力として無効化、T4必須残範囲。
名前の負対照 `web-design-parity-name-display-before-v1` exit1/46.822秒 SHA062d78985528cb0df7627c88c368e34dafcb99b2e2a4a42819d4c31aa41dafcd：保存済の修正前server（SHA2c504e731add45874425d95f641ea74d1a7aa60afc7a9b76e1f552a0fee0d505）で同じGUIを実行し、名前設定成功後の表示反映で失敗。生出力:
```text
ExpectError: expect(received).toBe(expected)
Expected: true
Received: false
Timeout 20000ms exceeded while waiting on the predicate
check-agent-name.mjs:164:268
```
修正後release buildと実画面検証は継続中。T4のチェック・全体受入率は変更しない。

`web-design-parity-child-name-build-v1` exit0/282.850秒 SHAa2ece62c8e2814dbdcc343969e1e0f5a56976ed041acd62ad16e6a37f01c95d4：release soda/sodactlを順にbuild。binary SHA soda=1348bfb04c73504cef2533d6682ef69e80b03c1953278d520cf04d5cb1d00b11、sodactl=d2517ae886498dcf0e8c07bc4a872bb095ea5002c21e06485d84c548025fe6f4。未コミットの編成WIPも含む作業treeの限定検証であり、正式clean smokeとは別。
`web-design-parity-name-display-after-v1` exit0/21.005秒 SHAe01bc894da6eedf9256603c690b0dc3b51123aa621c71a953e13ef5e749ac635：同fixture、実管理接続で名前設定しprimary display/Sidebar/PaneInfoの表示、同instance UUIDで6.5秒以上後の実採取、変更、null解除PASS。表示更新のための名前resolve/setや入力proof延命は行わない。
`web-design-parity-child-browser-v1` exit1/11.341秒 SHA89fb5d57d319ae246219d40626b189f08f9ec4f0818b26f3df443dd18af73db2：実CLI10field/revision、Sidebar本文4種、文字の隔離・readonly、追記はPASS。fixtureが原典にもないSidebar閉鎖後の行focusを要求して失敗。原典closeを照合し、既存の行可視性へ修正。グラフ閉鎖後は原典どおり親nodeへfocusする期待に修正。
`web-design-parity-child-browser-v2` exit1/30.796秒 SHAbf5e809be40da687e27cbe7ee016e5ad2fe3b55710d51775b6bd08594cfa402f：同製品でSidebarから閉鎖までPASS。graphはopen receiptを受け取るがreadを送らずloadingのまま。optional Boolean prop activeが未指定時にfalseとなるVueの規則とvisible判定が不一致。GraphWindowの既定active=trueを明示するnative接続側の修正を行う。生出力:
```text
ExpectError: expect(locator).toContainText(expected) failed
Locator: locator('[data-graph-view]').locator('[data-subagent-transcript]').locator('[data-kind="prompt"]')
Expected substring: "CHILD_PROMPT"
Timeout: 20000ms
Error: element(s) not found
check-child-transcript.mjs:193:125
```
修正前の実primary WSでchild_transcript_open成功・その後read0件を確認。原典にないnative側導入不具合として記録する。

`web-design-parity-child-web-v3` exit0/15.423秒 SHAaea59ddf2b5e6d3ca8602817d5687c729f68382585e029ee51868214d3701757：active既定値の修正後、候補type/build PASS。Rustは同一binaryを使用。
`web-design-parity-child-browser-v3` exit1/42.141秒 SHA5a91d8d609a6dc1f3cf560308a8f83685e7a40002616def39aac76a8d1cb6355：Sidebar全前段とgraph本文/閉鎖/親nodefocusまでPASS。次にfixtureが子窓の覆う端末中央をクリックしStop入力を作ろうとして遮られた。Stop/clearは私有actorへの既存管理接続から実hookを発生させる前提作成に変更し、利用者の表示結果はprimary DOM/WSで判定する。製品変更なし。

`web-design-parity-child-browser-v4` exit0/11.939秒 SHA4b26bc11b8eb8254b917f14d26c94d4758b176981b4c25a6d2c62e13977f8171：同server/修正後bundleで、実CLIの10field/revision/child一致、Sidebar/graphの実prompt/say/tool/result、結果の折畳み、HTML文字列を文字として表示、readonlyキー、追記、graph閉鎖の親nodefocus、再選択後の実Stopと継続追記、running=false、親clear後の窓/旧本文退役PASS。別WSのselector拒否・満杯・期限競合・親ABAのserver試験は準備/metadataまでで、このGUI証拠へ含めない。正式履歴・個別usage/送信・他provider・全体taskcheck/clean smoke/fresh finalは継続。


## T4 子個別利用状況（作業中）
原典のUsageService/Resolver/Accumulator/RecordReaderをrootが全文照合。`web-design-parity-child-usage-web-v1` exit0/18.707秒 SHA6520fc2bd738b6f097f3109ff75cd44fda61a8b0b25d351da3e773baad76db71：候補type/build、用途別所有/遅延open/親退役と本文回帰8件、数値decoder2件/Client197件PASS。Rust/実記録GUIは未実行。この後、原典の成功済み数値の継続を折畳みでも維持するため、同mounted identityのselectorを表示需要とは分けて保持する修正を準備中。

`web-design-parity-child-usage-web-v2` exit0/15.082秒 SHAf043c377ce15a1d3ff6fbbd60c59d4e1aec3af77de929a5b71b3f051d1773b55：候補type/buildとusage owner4件PASS。同mounted identityの選択を折畳み・inactive中も保持し、非表示中のread無し、再展開同selectionを確認。
`web-design-parity-child-usage-check-v1` exit101/10.512秒 SHAa4c600e117ef07664b12fbaed21c3fee2e3fb6d4e1ee0ff0aa3bf8d8d0a540c7：protocol unitのUUID生成feature無しでコンパイル失敗。テスト定数を既存試験同様from_u128へ修正し、依存featureを増やさない。
`web-design-parity-child-usage-check-v2` exit0/117.993秒 SHAabd52288f661c6d001278f4da7b89568f1510e1a9bfb0e5d378e1d8aac49777f：protocol/json unit205＋integration14、子数値/source4件（実4MiB超・長行断片・末尾/追記/置換）、server tests metadata、対象fmt PASS。この後、Tracker満杯で未記録となったStartが対象IDの旧停止証拠を残さない修正と対象unit、before_flushの検査を既存closed_without_replyへ置換した。これらと実serverテスト・最終binは継続中。

`web-design-parity-child-usage-server-v1` exit101/436.610秒 SHA9fc61b67c83600d4017c815a433c5b5c8b2ffa251d4ce9705a179dee43d769e5：満杯時の未記録Startによる旧停止証拠失効1件PASS。serverの初回実target試験は、before_flushで止めた時点で既にstart_sendが実送信し得るため、送信済みlive replyを閉鎖期待が誤って失敗。rootがpublication.enqueueと利用中tokio-tungstenite::Sink.start_send→writeを一次照合。送信済み返信を撤回する保証は追加しない。既存publication_fixture（送信開始前）でStopを受理しagent_changed、同じselectorの次readがunavailable＝継続許可未付与を確認する試験へ修正。製品コードは変更していない。
`web-design-parity-child-usage-server-v2` exit0/423.289秒 SHA75a8d018bcf5354f96a1f6e33476c3bb9ea0f1e82f10441b314f00560c36b623：最終release soda build、上記送信前競合/継続許可の実server試験1件と既存子本文のconnection/Stop/親ABA試験1件を実行しPASS。server全1629件の実行とは数えない。新GUIの実記録数値検証は継続中。

`web-design-parity-child-usage-browser-v1` exit0/18.565秒 SHA6ab19a8dfd803cf9039b7c4192f4d7d446f480df7193b03afabe1ecacedec67a：実私有Claude hook/JSONLと候補GUIで本文未openのPaneInfoから子自身の入力11/出力3/cache読5/cache書0/context16を表示、同じ記録の重複除外、別の既存子会話窓で成功後のStopと追記13/partial、折畳み→同selectionの再展開/追記17、親clear後の旧数値/窓退役PASS。最終soda SHA6b014d3a63a9d3b8e8ff9b1cbbad599fac82d1f691ef16acf67db5c96999af87。作業treeの限定検証であり、編成WIPを除いたclean正式smoke・正式T4taskcheck・全provider/履歴/送信の受入は継続。


## T4 fork自動命名と最初の通知
`web-design-parity-fork-names-web-v1` exit0/16.942秒 SHAf4be7db3454321a4184b3f8769830db12715c589a27994afe1b605ecafbc58fc：候補Vue type/build、厳格reason/checkout残存と未知理由拒否のClient対象2件PASS（195skip）。
`web-design-parity-fork-names-check-v1` exit0/85.668秒 SHAbbd42d31f941dfa2e8dd169488180405e012fb74b3ef622824d1282633d42fd2：management-client fork関連3件、対象fmtとserver/CLI tests metadata PASS。
`web-design-parity-fork-names-server-v1` exit0/551.129秒 SHA8570d312c417cd786681dc9c746f459e489e7224a8758fec67ebb444f6d1a932：候補99/長名/UUID fallbackと予約衝突/解放/容量の実server unit2件、既存fork preview/receipt不明/予約非残留の実server1件、release soda build PASS。
`web-design-parity-fork-names-browser-v1` exit1/37.462秒 SHA9dd9ddb30f51d509c2e336984879737ae97e67fc6c5553a9512ed129179dff20：実launch/信頼確認→composerとdisplayの実子idleは成功、fork専用はdetecting→detection_timeout、名前未確定。D52の修正前証拠。生出力:
```text
Expected: true
Received: false
Timeout 30000ms exceeded while waiting on the predicate
check-fork-names.mjs:204:223
```
`web-design-parity-fork-names-server-v2` exit0/261.148秒 SHA644862afab6c95311bee82f06ee86f4f43e65f293e88027db78bc10ffee7fe8f：Busy一度だけ再試行の対象fmt/server tests metadataとrelease build PASS。大きなserver unitの再codegen/全量実行は繰り返していない。
`web-design-parity-fork-names-browser-v2` exit0/45.886秒 SHA29c611161721dd4907e82c9ac9a34a7da94c8c902914174cf09aec042f1fde70：同じfixtureで通常NameSetの実親workerから2回のGUI fork、起動各1回/別実PIDとargv/cwd、trust→ready、別child pane/run/実observed UUID、worker-fork/worker-fork-2のprimary WSとSidebar、実readiness完了PASS。
first noticeの基準 `web-design-parity-fork-notice-before-v1` exit1/61.473秒 SHA67af970257f2cd28cd31891d921e9098ce9b983790020a046c8af83739db5e9a：保存した名前変更前bin（前節child usageのSHA）でもnotice partial。canonical echoで長文がcomposerを変えるfixtureを、既存予約fixture同様のraw TTY/BPと実bytes受信へ修正。guard/製品は不変更。
`fork-notice-before-v2` exit0/50.968秒 SHA630d889ef45b77be0c462303d40dbb64cec4b93bce1b834a9f4f21fd2e78f1ab：同旧binで実worktree notice sentと本文1回/実raw PTY/primary描画PASS。
`web-design-parity-fork-notice-browser-v1` exit0/43.205秒 SHA0a8f42cdde0fe2f49953ec60bcdf575d35933afac24b341f7e79307e8798e430：名前確定段階を加えたbinでも、実safe path/dirty/branch拒否、notice on、起動/実checkout、同operationとchildのsent、元/子pathを含む本文1回、primary CHILD_NOTICE_RECEIVED PASS。両最終GUIのsoda SHAa95bcf1852cad90d9ce2886f00c49b86b721e33a2cd2dd395dde1bd59bba01ae。
最後に既存prune_closedを予約guard外で1回呼ぶ清掃を追加し、`web-design-parity-fork-names-cleanup-check-v1` exit0/91.614秒 SHA912c941e4735377887596b84185a3a70e9fce66b62f88fc0291b2d5aa656c505で対象fmtとserver tests metadata PASS。この1行を含むbin再build/GUIは正式T4clean smokeへ継承。今回GUIは作業treeの限定検証であり、全99同時占有、手動名前競合/切断、その他provider、unsafe path GUI、全体taskcheck/正式配布は未了。


## T4 Codex子の一覧・正式履歴（検証中）
固定原典の正式SubAgentActivity/EOF/子関係をrootが照合し、pure fold/stream、実ファイルの継続scan、通常WSと既存Vueの子一覧・履歴を接続している。現時点では本文/個別usage/現在turn/control socketは未接続で、GUIとserver実行は以下の段階から継続する。T4チェック・全体受入率を変更しない。

- `codex-children-domain-v1`: exit101、11.867秒、log SHA256 `b7a9467aa25fafce96f4fc5a2943cd7483a23967a11c793c4aa0fed7bf33012d`。新試験のJSON数値literalがi32へ推論されるコンパイル失敗をu64明示で修正。
- `codex-children-domain-v2`: exit101、14.470秒、log SHA256 `2540c099d289fdb23b04ab56c6e9470a922fafdc8b78fa1109d426382e23dbd8`。11件中10成功・同長書換えnamespace1失敗。失敗時source写しはprivate `codex-parent-before-namespace-fix.rs`。生出力抜粋:

```text
---- source::codex_children::tests::same_length_rewrite_and_missing_source_retire_previous_facts stdout ----
thread 'tokio-rt-worker' (732030) panicked at crates/agent-usage/src/source/codex_children/tests.rs:124:9:
assertion `left != right` failed
  left: Some("e27a4d0d522e9f720a1db5ea97e3dc4244c09684cb5a6051d86050659a3a7d5d")
 right: Some("e27a4d0d522e9f720a1db5ea97e3dc4244c09684cb5a6051d86050659a3a7d5d")
```

- D54修正後 `codex-children-domain-v3`: exit0、10.029秒、log SHA256 `4f6c489f9b12b0bfa75a0ecca83f8070cb345738dfb792a65d1d09c866665783`。同じ11実試験成功(他100 filtered)。範囲は正式親子/重複/将来kind/256と2万上限、通常行256KiB・巨大対象外行の構文/UTF8、4MiB超の継続、途中EOF抑制、同長/交換/欠測/cwdとunknown表示。対象scoped rustfmtも成功。通常JSON行には既存depth24/nodes8192制約を維持し、TS JSON.parseの無制限読取りと同一とはしない。20k event keyは既存SHA256の固定32Bで保持し本文を蓄積しない。
- Web `codex-children-web-v1`: exit2、14.500秒、SHA256 `0bec37fa5ac63dbd677dece373810fa344bcaa3ba761f1b4813aa0ff564505a7`。strict検証済みterminalStatusの推論がstringへ広がった型エラーをunion明示で修正。
- `codex-children-web-v2`: exit0、23.032秒、SHA256 `eea81ad7ff0751509a96eba765ca4954c7a4f16621815bff02b9e262ece24ea7`。candidate型検査/ビルド成功、candidate owner/既存子本文/usage/履歴12件＋通常decoder/既存Client等205件の計217件成功。配布候補はこのbuild。実GUIの成功をまだ含まない。
- Rust `codex-children-metadata-v1`: exit101、94.727秒、SHA256 `f538f67947831b736860a494b6cd4308fd24fb9e301fd86e295f4f8046b70d28`。protocol新規2実試験成功後、server側のmethod可視性不足で型検査失敗。runtime内へ可視性を合わせて再検査する。

コマンド/exit/実ログのimmutable receiptは `.git/aidev-notification-fixtures/local-work-inspection-primary/codex-children-*.{json,log}`、jobと準備fixtureは `web-design-parity-primary/`。全面server/E2E/他OS/正式別worktree smoke/画素比較/独立T4taskcheckは未実施のまま。

### Codex一覧・正式履歴の限定実行結果
- `codex-children-metadata-v2`: exit0、73.848秒、SHA256 `368b56e07d78bf416100c8f8deebdba1f380e6627709eee6c8671a2dec8d52d8`。scoped fmtとserverのtestsを含むrelease型検査成功。
- `codex-children-server-v1`: exit0、695.959秒、SHA256 `9f492b32a3fa39ffc8610826c2de7bcc290473ca2939a0449d80bb2360a93725`。soda実バイナリbuild4分19秒、server lib対象codegen7分12秒の後、Codex親cache分離/同時実行、実rolloutの途中EOF・entry/revision維持・followup失効・差替え、親End時の公開拒否の実3試験成功(1632 filtered)。全server試験の成功ではない。この最終binには45539b7fのprune_closedも含まれたがfork GUIを再実行したわけではない。
- 実GUI使用bin SHA256 `fbf66478fb97a9d26ec86095902ae9cf339ab6c24c9864f7047ba4198f2d7f46`。private state/HOME/実UID/loopback、実owned PTYとCodex形式のredacted Python actor・正式SessionStart hook・JSONLを使う。稼働実TSや実資格情報を使用しない。binは保存済workspace関連WIPを含み、正式clean commit smokeではない。
- `codex-children-browser-v1`: exit1、66.722秒、SHA256 `ac3d23d86835e1b9f3d1462c08704bcf3b5372d1652e397e0d6e3042654aea16`。2子/別親除外、既存Sidebar表示、completed履歴、interacted後履歴退役、未完EOF抑止と改行後復帰は通過。最後のclear入力が35文字のsession IDとなり期待親に変わらず失敗。primary browser送信時点でも1字不足、全送信済pane_inputのACK成功。原因未確定。
- 速度/製品/制限を変えず入力イベントとexpected/送信/actor受領の完全一致を記録した `codex-children-browser-v2`: exit0、39.311秒、SHA256 `2afc0df0e951b2814cf4059c345a137caf9563577a831c7f5554b66e9a770cd3`。同bin/同候補bundleで前記全経路と正確なGUI文字入力・新しい親の記録欠測unavailable/旧行退役まで成功。返信本文のpatch/mockやguard無効化は無い。実制御ソケットの稼働状態・子本文/個別usageは未接続で無効表示、0件とunknownを混同しない。
- 残検証: 初回1字欠けは再現しなかったが、native-connection.sendInputが各keyに異なるguard closureを渡すためClientの同guard coalesceが働かず32件上限へ達し得る経路を静的に確認。因果確定や修正済みとはせず、T3/T7の入力・高速連続入力の残代表として引き継ぐ。本文/usage/現在turn/control/別providerとT4全体点検・正式配布受入は継続。

### Codex選択本文・個別usageの限定実行結果
対象は5ed14cc5上の未コミット候補。D55–D57のactive/formal history selection、用途別成功期限、正式親子ファイル、数値accumulatorを既存Vueへ接続。T4は継続・未チェック、配布入口と全体受入率は据置き。

- `codex-selected-domain-v1` exit101/16.601秒 SHAff68154e7110a296d08c3acac444a1b1ce4214ce4c5ec74e7de45044fa6b1522: Result型推論を明示し、Linux専用source moduleのcfgを修正。
- `codex-selected-check-v2` exit101/20.516秒 SHAb96c6f9daef3fa1a7ecc619bf0d66e9876d472ab1987ee4ff75fda7ab74d4b56: agent-usage121成功/新規2失敗。親headerだけで正式EOF metadataを期待していたfixtureへ正式started行を補う。`codex-selected-check-v3` exit0/90.164秒 SHA74ba64267cb8f68c93ab710195918f149071cf677338b641e0a34f8c8ef6b49e: source7（前記2を含む）、protocol6、scoped fmt/server tests metadata成功。123件を一括再実行したとの意味ではない。
- `codex-selected-web-v1` exit2/15.619秒 SHAc03e1ea4c87fd0aaf41d662acdcc2bc600c0c67eb584460166f014f7d7934d75: 履歴ownerの推論をshallowRefで明示。`codex-selected-web-v2` exit0/23.354秒 SHA5bbe2c500f8d07c773a4da48ebe13767c6bb40a3edd87855a0a2bc60a670fd42: type/build、candidate13＋通常200の実213件成功。
- `codex-selected-server-v1` exit0/550.524秒 SHAa34bb950421a7275363d3f465cd8d71bde6aa084f06f7e7f419bcb36e6d30a74: release bin build/対象server codegen後、Codex選択3件（proof2と実WS複合1）と既存Claude usage選択1件成功。全server試験ではない。使用bin SHAecc617cf266d910bc314a533199302262e56051876539fea546289d024afcd3d。保存済workspace WIPを含み、正式clean commit smokeではない。
- `codex-selected-browser-v1` exit0/23.010秒 SHAfd5938dabecba6973cc903ab7639f66edb27f0047822b328ebf78d29cf6f50df、最終入力修正bundleの`codex-selected-browser-v2` exit0/20.542秒 SHA3cf87c5d74d4bb9f0b84574a320a5f3a9db4be877d8e50d3eca4b6a38d06f5c5。同bin、隔離HOME/state/実UID/loopback、owned Python PTYと正式SessionStart・親子JSONL、primary browser WS/DOM。子Aの本文とinput80/output7/reasoning2/total107/context25/window1000を親累計5200や子Bと分離。折畳み再展開、Stop後継続・usage partial、閉鎖後の正式entry選択、interactedによる旧選択退役、親clearの正確な実入力を確認。現在turn/control socket、他provider等・正式T4点検は未了。

### 入力結合の回帰修正（D58）
既存Client/FakeSocketで最初のpane_input ACKを保持する。独自transport mockではなく実native adapter経由で、byte上限内の連続keyを送る。privateの修正前source写しとimmutable receiptで対象を識別する。

- `native-input-coalescing-before-v1` exit1/3.366秒 SHA55b280afaab2dd77626b39082187554b393998689437cc35a0928544ecb497c1: 新規通常入力1失敗/既存graph1成功、197skip。生出力抜粋:

```text
FAIL tests/client.test.ts > native adapter preserves rapid keystrokes behind a held input receipt
AssertionError: expected [ 'input_limit', 'input_limit', …(32) ] to not include 'input_limit'
❯ tests/client.test.ts:3262:25
```

- `native-input-coalescing-after-v1` exit0/85.635秒 SHA3431e7450463315b017ed9ea4ae09b3b5dcc91cf669e724cc60063efbac0a63a: 通常Client199件＋candidate11件、type/build成功。
- `native-keyboard-coalescing-before-v1` exit0/15.095秒 SHA7e47bdf6b9a9cc4e046cac8592d1ae6733ec61989f293c53099a07751601a8edは誤ったfilterで実0件/202skip。検証に数えない。正しいfilterの`native-keyboard-coalescing-before-v2` exit1/13.957秒 SHAf2d5dc79b75daeaa23e0f95087b1d6382594c97d8896a268b36f8576a22e21ad: Kitty2失敗/別pane拒否後release1成功。生出力（ESCは読める表記へ置換）:

```text
FAIL tests/client.test.ts > Kitty physical repeat retains every encoded key behind a held input receipt
AssertionError: expected [ 'input_limit', 'input_limit', …(31) ] to not include 'input_limit'
❯ tests/client.test.ts:3308:27
FAIL tests/client.test.ts > Kitty input cannot revive a queued key after its owner became invalid
Expected: ESC[97;1:1;97uESC[100;1:1;100u
Received: ESC[97;1:1;97uESC[98;1:1;98uESC[100;1:1;100u
❯ tests/client.test.ts:3336:20
```

- `native-keyboard-coalescing-after-v1` exit0/16.050秒 SHA455e9019e92f427db00f6edfbe80297261712ff2383b62f915216bcb24d93aa3: 実Clientの新規Kitty3件＋既存keyboard3件、type/build成功。この最終bundleで上記browser-v2も成功。最新snapshotのmode変更、同一ownerの結合、失効済queued keyの非復活と別pane拒否後のrelease保持を確認。
- 原始コマンド/exit/ログは `.git/aidev-notification-fixtures/local-work-inspection-primary/{codex-selected,native-input-coalescing,native-keyboard-coalescing}-*.{json,log}`、job/fixtureと修正前sourceは`web-design-parity-primary/`。稼働TS/実資格情報不使用。全体server/他OS/正式別worktree smoke/全画素比較/独立最終reviewの代替ではない。

### Codex runtime状態・現在turnの限定検証（継続中）
5118982e上のD59候補。rootが原典ControlStatus/Socket、ChildTurnStream/ObservationCache、NativeSubagentTranscriptと既存画面を直読して接続。起動時model/effortの転用はしない。非巡回の保存済みturnも軽いmetadata/path probeを通し、追記/交換/欠測なら旧値を表示しない。既存catalogと状態照会の物理socketは共有2枠、子0は接続しない。

- `codex-status-web-v1` exit0/15.546秒 SHA26493877355915ba028ad50a1e3c60d5a5aed31426d8cce229d9ecca5137546a: candidate型検査/build、projection/子本文owner10件、通常strict decoder4件の実14件成功。候補bundleはこのbuild。まだ実daemon/GUIの成功を意味しない。
- `codex-turn-domain-v1` exit101/10.615秒 SHA36d3e665410f47a4e566b88030ac71cc4e98a0e11b8e7b6bccbc52a479bb6a6c: 129成功/新規tailとsuffix2失敗。fixtureがjson!のキー順により巨大payloadの後へroot typeを置き、既存4KiB discriminator制限に当たっていた。rootが原典のtype-first巨大fixtureを再確認し、2箇所の生成順だけを修正、製品parser制限は変更せず。
- `codex-turn-domain-v2` exit0/25.774秒 SHA32f92a2fd7f2dd91ed2b9b899c44274f72d523a34a334738c05cf80a85c57a1e: agent-usage全131件成功・scoped fmt成功。新規8件は巨大turn/irrelevant record、payload先行/nested偽値/UTF8/重複、birth、tail高速、prefix未完中suffix新値、追記/交換、configured source/probe欠測と退役を含む。
- `codex-status-check-v1` exit0/95.936秒 SHAc3361093535272fbcd61a400bac33b0389e773ed72756f27041b110416a14861: scoped fmt、protocol child_transcript実2件、server testsを含むrelease metadata成功。実server試験・起動の代わりではない。現在対象release buildと実UnixWS試験を実行中、T4未チェック/82.7%と67.2%据置き。親draft/子direct送信、残provider等と正式配布・独立T4点検/最終reviewは継続。

immutable実行receipt/logは `.git/aidev-notification-fixtures/local-work-inspection-primary/{codex-status,codex-turn}-*.{json,log}`、jobと私有提案/fixtureは既存`web-design-parity-primary/`。実UID・隔離HOME/tmp/stateを使用。

- `codex-status-server-v1` exit0/749.353秒 SHA5a070ec863bd5c30d999e52097678188ca1cbbe6dc504e8808d3bd699532b3cd: bin build3分42秒、対象server test codegen8分31秒、catalog実9件（新状態/daemon/socket/空子と既存model経路を含む）・公平巡回1件・既存Codex選択3件の計13件成功。全server成功ではない。
- 実GUI bin SHA85e44c5f0e951dd9073bd712a443127ee530fee70dd1f4b9774d9db116ee345c、保存済workspace WIP含有。`codex-status-browser-v1` exit0/40.076秒 SHA5e6e1fa36939669f3bedabe6ab4231ea982e00fce2e3972e5d433f028e98dba5: owned実UnixWS daemonとCodex形式実PTY/hook/JSONLからprimary wire/Sidebarでworking/idle/unknown、現在model/highと子窓本文stateの切替成功。fixture Unixsocket上限のため作成前に0700の短い私有/tmp prefixを選んだ。
- rootがfixtureの子本文選択IDの参照を、先行graph窓の選択ではなく実際に開いた会話窓のopen時点へ限定した。製品/binary/bundle不変の`codex-status-browser-v2` exit0/35.840秒 SHA8a79faa9c4788257d4d580147647465bc1f3e6ed4977132db5056f2a6c86c990: 同state/model・本文runningのunknown→idle→working、独立usage/Stop後継続/正式history/親clearも成功。reply/stateを書き換えるmockは無し。
- 継続指摘: root/Solの資源静的監査で、親64cache×親ごとのturn64=最大4096走査状態と判明。原典の全体64より大きいため、既存Cache内の単一global64 mapへ移し、Arc浅コピーと最大4 advanceのみ深コピーに直す。現在は未修正・未検証であり、上記成功をメモリ上限の是正成功とは数えない。private `t4-codex-turn-cache-budget.md`、準備中`next-codex-turn-budget`を参照。理論上限の話で、実測RSS/PSSの値ではない。正式T4・配布受入は未了。

### Codex共有上限と子/親への送信（検証継続、未受入）
実装・短い型検査をまとめ、同じrelease targetを利用。親の期待するReportRef/name/tab/projectを落とさず、子のRPCはstart/steerの一回だけに限定する。既存SubagentConversationControlは専用portへ型を狭め、rootが直読した原典の全23試験ケースをfixture接続だけ直して再利用した。大きなsource/core/通常serverの全面再試験は追加していない。

| immutable run | exit | 秒 | log SHA256 |
| --- | ---: | ---: | --- |
| codex-turn-budget-check-v1 | 0 | 80.663 | `feef586e2d58e171b04d0fb435aecd744c5a2b2169395c86fcab2b1b7e9a670a` |
| codex-input-check-v1 | 0 | 136.206 | `b910a415211ae1a05933d62ef43be0d269e23b0ca72ef11376f227863f7a09cf` |
| codex-control-feature-before-v1 | 101 | 0.907 | `744dcd19dcdfe20f189ec983c17112fdcde7fe28f76c509e0d5f5290493e5268` |
| codex-control-feature-after-v1 | 101 | 0.299 | `c26efaafcb8871575918fa08d19276e36fa80b30e93d689cae31fb6c7e9d55e7` |
| codex-control-feature-before-v2 | 101 | 0.246 | `68d524647c7fd09198c6ae200f75e69ec5f5f484395c4f2df183de11d7bd27a1` |
| codex-control-feature-after-v2 | 0 | 0.302 | `14decbb03234b1d6de612d9500719397b801e4f9bcf330cd36f51494fd02ba9f` |
| codex-input-check-v2 | 0 | 79.274 | `a12f72b8d054c9ff7585fce787ac8c53aa6f3ab6e582627396ce8697286c45b3` |
| parent-prompt-web-v1 | 0 | 28.638 | `b11f8c507f3c9df733e277b773b4ee6e900e508470ae0ca36a1291bdcc876482` |
| codex-control-web-v1 | 0 | 18.102 | `2b379e987570a1fcb890e72af676cf6c21b3d581d5bcfcbb3277ef74d69baffd` |
| codex-control-web-v2 | 0 | 57.901 | `244b8372c4740c4667fbaceb492839de8d05bb1e907425df16f16f8f3087cd1f` |
| codex-input-server-v1 | 101 | 722.495 | `a2e781d4ba70b095ca17b230d094df20efbdf7e38ba048c521311ce9f0446855` |
| codex-input-tests-short-v1 | 101 | 1.246 | `33f59c25d3af53a60a97bee5f2eb12be3c8cea3ae2fcd73bf86f5b05e37a9f4a` |
| codex-selected-backtrace-v1 | 101 | 0.201 | `e68ec6805f5a37efe0fe0f0163da2fd4ba0dc1faab190a7ee5e9cc1219530e41` |
| checked-prompt-test-v1 | 101 | 0.65 | `2274e5cf7669b1ec068af5ba1b9bf150f0f1bd08a75a559ff0a12f8b3f3b335e` |
| codex-input-browser-v1 | 1 | 29.734 | `3e25284433f50167bb97fe7597d049ffefa484b5612d7007a5eee631dc99a4bd` |
| parent-prompt-browser-v1 | 1 | 68.237 | `25a4c06e9c1a3699f6c3d25a3e9ec09d8f3a8fe4d2352014cac11f3d6d0bcd3d` |

範囲と判定:
- budget-check: source turn8件とserver tests metadata成功。input-check-v1: child_control protocol1、agent_prompt2、source子/turn/control21件とserver tests metadata成功。input-check-v2:親gate保護・feature修正後のscoped fmt/server metadata成功。
- JSON無効のbefore-v1は新module含む28error、after-v1は同work先行3moduleの未gateにより23errorで依然失敗。agent_display/child_usage/codex_childrenも既存json featureへ置いた後、child_controlのguardだけを戻したbefore-v2は5errorで失敗、正例after-v2は成功。各負対照は元のbytes/modeをfinally復元した。before-v2生出力抜粋:

```text
error[E0432]: unresolved imports `crate::child_transcript`, `crate::pane_invocation`
   --> crates/protocol/src/child_control.rs:2:13
    |
  2 | use crate::{child_transcript::Open, pane_invocation::parse_id};
    |             ^^^^^^^^^^^^^^^^        ^^^^^^^^^^^^^^^ could not find `pane_invocation` in the crate root
    |             |
    |             could not find `child_transcript` in the crate root
```

- parent Web-v1はtype/owner1+実Client2件（新規receipt2件はfilterに含まれず、後のcontrol Web-v1で実行）。control Web-v1はtype/owner3＋通常7（decoder2/Client5）。control Web-v2はtype/原典controller23+owner3/残Client1/build成功。現在candidate-distはこのbuild。未知返信・失効前未送信・実受領後のUI owner変更・scope/重複/期限/draft/unknown非再送を検査。未接続の旧dotted RPCを物理WSに送らない。
- input-server-v1はsoda bin3分53秒（SHA `3f9b6e43af59a155ef462fd69e3de15faf6707a5d576977c59573b8373b0d45c`）、server test codegen8分03秒。最初のdirect4件中1成功/3件はfixtureのUnixsocketが長いTMPDIRでSUN_LENに達してbind前失敗。quotaや製品codecの不具合とは判定しない。同じコンパイル済みtest binaryを0700の短い私有TMPDIRで起動したtests-short-v1では4件すべて成功（親管理のcanAccept拒否、試行前失効、書込み後のcaller閉鎖/logout、物理settlementとunknown receipt）。global cache実5件も成功し、全親合計64・他親active/pending保護・LRU/namespace/親退役を確認した。
- 同runのcodex_selectedはproof2件成功・拡張した実WS1件が空JSON解析で失敗。backtraceでも0.16秒のSocket.valueで再現。追加control操作で同じ接続の管理RPCが23回になり既存20回/秒制限に達した可能性があるため、direct段階を独立した同一owner接続へまとめるfixture限定修正を準備。製品の上限は変更せず、現時点で修正後成功とはしない。
- checked-prompt-test-v1は最初のreply parseがNoneとなり失敗、まだfull writeの受入根拠に使えない。input-browser-v1は実画面から子へのstart/steerがそれぞれ1回・実masked frameの本文/宛先/request UUID・accepted返信/draft消去まで成功後、親9項目送信がrun_changedで拒否され失敗。親のみのfocused browserでも同様に失敗。保存文書のproject/tab/paneと要求値、同ordinary agent UUID/nameは一致したが、複数guardが同じ拒否へ集約するため原因は未確定。
- 親拒否の切分け用に固定ラベルだけの一時traceを私有rootビルドへ追加する。ID/text/path/tokenを出さず、保護を無効化しない。traceは本体の最終変更へ含めず、原因特定後にbytes/modeを復元する。原典の通常観測ではreport gateを作り直さないことを再確認し、未確認の採用順変更を原因修正として実施しない。

全体受入率82.7%/完全67.2%・T4未チェックを維持。正式T4taskcheck、配布入口/全画素比較/clean committed smoke・fresh final reviewは未了。上の限定成功と実測memory/RSS/PSSは別で、今回メモリ使用量の実測は行っていない。

- 親送信の切分け: `parent-trace-build-v1` exit0/190.409秒 SHA `d5f4b8eabcce72f75340b68b6ff022f4aea24b5ce919a121aed99a5fa4417b86`、固定stageのみの一時診断binで `parent-trace-browser-v1` exit1/27.101秒 SHA `2b34a70224e3b7d48303037a1a8816b695eaf67469bab97f3cae466ebc0b73a2`。enqueue前検査は通り、owner側で拒否された。診断用2ソースはbytes/mode復元済みで、製品へtraceを含めない。
- rootが `agent-observation::codex_prompt` と実fixtureを直読し、Codex模擬画面のprompt直下にClaude用罫線が残り、footerが一致せずunknownになることを確認。Python VTは実ASTの先頭27で正常。fixtureの余計な罫線だけを除いた `parent-composer-browser-v1` は exit0/10.422秒 SHA `5ee7351e0c288e06778e0641f2c232f2c734e22cd7988cce7cd889564dafb5bb`。実9項目宛先、PTYへの1回だけの書込み、full receipt、同draft消去、親clear後の旧宛先非送信が成功した。製品guardは変更していない。この実行は一時診断binのため、通常bin再build後の同じ利用経路確認は継続。
- `codex-input-server-v2` で通常binを再構築し、短い0700 TMPDIRとfixture接続分離後の対象server試験を実行中。unit親送信の失敗応答を表示するassertだけ追加し、原因未確定のまま成功扱いにしない。

- 通常binの再構築は完了し、SHAは一時診断前と同じ `3f9b6e43af59a155ef462fd69e3de15faf6707a5d576977c59573b8373b0d45c`。`codex-input-browser-v2` exit0/16.303秒 SHA `c314a5085ca49b42602176e75c9bf6fb046b097cae4d5736e87c926a71d4b939` は固定candidate bundle/通常binで成功。子startとsteer各1回の実frame/UUID/本文・accepted/draft消去と、親checked全9項目・全量PTY1回・full receipt・clear退役を同じ画面の経路で確認した。診断binの成功に依存しない。

- `provider-usage-browser-v1` exit0/13.127秒 SHA `8187247dbed5a7e06dac7c04b4fe0831f16b2c2751262d786f3632c816b0938d`。同じ通常bin/固定bundleでCodex/Copilotの実記録・hookから既存dashboard/pane情報へ121→180の追記を確認。Codex累計/context、Copilot記録分・0.100→0.150 AIC・premium 2→7を実primary wireとDOMで照合した。各々同pane/runの空会話へ切り替え、replacementの実not_recorded返信と旧数値退役が成功。アカウント全体の枠・未対応providerや分析の成功を意味しない。

- `codex-input-server-v2` exit101/637.793秒 SHA `d4309e5562f1869d4e30de885309ea7d56a6b379e095f4420d9ad431008dd04f`。通常bin3分07秒・test codegen7分27秒。project純粋試験は成功、checked prompt実WSの最初の応答は下記のrun_changedだった。GUI成功でこのunitを代替せず、固定stageのテスト限定診断を一回のbuildにまとめて切分け中。

```text
checked prompt first response: {"error":{"code":"run_changed"},"id":3}
```

- 同じ新test binaryから未実行範囲を実行した `codex-input-tests-short-v2` exit0/1.626秒 SHA `f2c7041a4de5847d86dac11205a033315654b9626f5fa6010f9b5b5039b4e7e8` は実14件成功。direct4、global cache5、Codex用途別選択/再birth/旧flush3、project/tab一致1、表示名/期限1。管理RPCの増えた選択試験は同じownerのcontrol接続へfixtureを分けた後に成功し、製品制限は維持。
- graph別tabの限定GUI `graph-other-tab-browser-v1` exit1/76.548秒 SHA `6821e380fc6b25b084eb7df1f4df8f4f30c0c2e859684219fd943b6f632d5d48` は窓の実開始/ACK・Aへの実入力までは成功。rootが原典 `GraphTerminalController::select` を直読し、窓が全体のtab/pane選択をAへ変更するため「閉じると元のBへ戻る」というfixture期待が誤りと確認。Bを明示選択するfixture修正後のv2は exit1/27.901秒 SHA `0b474f30fbeee8dbe583eee550534f4e13558660720cab03fb1362b6db12720f`。Bのfocusは成功したが入力frameが0件で、実入力復帰は未成功。primary診断とadapterを確認中。遅延/hiddenの成功を主張しない。

- graph別tabのv3は、新しいBの実terminal_beginと同run/sequenceのprimary ACKを待ち、自然focusを維持して実入力。`graph-other-tab-browser-v3` exit0/15.716秒 SHA `70c699b348612ed7493a740a624d11235987ca4add462273a5d37bc976587d0c`。別tab Aをgraph窓で選択→実start/ACK→Aへの実入力・独立した出力行→close→B tab選択→実start/ACK→Bへの実入力と独立した出力行が成功。両段階で他paneへの入力frameが無いことも確認。製品変更なし。v2は描画前入力を断定できないが、DOM focusだけではpaintedのガードを満たす証拠にならないため、fixtureの待ちを実ACKへ揃えた。

- `parent-unit-trace-v1` exit101/420.032秒 SHA `a631e8e9fe6c92fd001c020d5f7934b2af9c4847abbb0bd0042290f8ed589f76`。固定labelは `CHECKED_TRACE origin_actor_mismatch` だけでownerへ到達せず。root/Terraが原典ではなくnativeの実 `ObservationProbe::has_foreground_job` と起動fixtureを確認し、Codex役自身をPTY session leaderとして起動していたため `group != PTY root pid` を満たさず、受理済reportにもforeground originが残らないと特定。GUIはbash内の別jobなので一致する。
- 診断を加えた3製品sourceは保存bytes/modeへ復元し、CHECKED_TRACE/CHECKED_OWNERが無いことを確認。fixtureだけを通常bashから既存pane_inputでactor起動へ修正、captured fileの生成を待ってから同じactorがreportする。保護条件・上限・物理入力の製品コードは変更しない。`parent-checked-final-v1` を通常test buildで実行中。

- 最終 `parent-checked-final-v1` exit0/410.542秒 SHA `d93aaa088602c65a8305238b89f7f04fd845178b539a70fffb674b4afdead1c8`。通常test codegen6分47秒、実2件成功。bash内の前面actorへ最初のhelloを全量1回だけ届け、同runのreport clearを物理書込み前に受けると既存receiptがunwrittenとなり、captured bytesが増えないことを確認。project/tabの純粋試験も成功。これでこの区切りの未解決失敗は解消。診断3sourceは復元済みで通常test binaryにtraceを含めない。
- rootの最終点検: owned Rustのみskip_childrenのrustfmt check、git diff --check、aidev verify --strict成功。別件11WIPをステージ対象から除外した。全体test・正式clean smoke・T4正式taskcheck/final reviewの成功とは数えず、T4は継続。

### アカウント利用枠の接続中（D62、未受入）
`bbef40ce` を通常の作業branchへcommit/pushした後、同T4のアカウント取得へ継続。rootが原典のsource/producer/表示とnative実装を照合し、Sourceのquery間idleが2秒/fileへ混入する点・16MiB無枠のpartial、およびbackend待機slot/旧確定値・原典labelを適用前に修正。共有Brokerの同時2枠・既存Sourceを維持。

- `codex-accounts-domain-v1` exit0/25.216秒 SHA `ecd412ec2f9e5a0a35d53eed20445a62007c22a30ee589e7411efc6bfbaa9ca1`: 新pure/source実11件。実0/小数/欠測/limit_id、逆境界・巨大行・未完、追記/交換/memo、4MiB超の継続、query間idle2.1秒、16MiB上限とmemo後のpartialを確認。
- `accounts-check-v1` exit0/112.729秒 SHA `a07d2d8da4019aaca57c39c480397922491753bee1f0a4a0403bccf1f8616a81`: protocol新実1件、json無効のrelease check、server testsを含むrelease metadata成功。実server試験・GUIの成功ではない。
- `accounts-web-v1` exit0/29.735秒 SHA `9578a813fb0f766dddb95e1a15d2e08145a01afebcf6ec22d758c78e267d9d32`: candidate型検査と実12件（既存pane ownerを含む8、strict decoder3、Client1）。pane無し需要、単一in-flight、close後の旧応答、raw0/Claude1000超、cacheの実時点と要求scopeを確認。候補bundleのbuild/実daemonとの結合はまだ行っていない。Claude producer/導入解除と数値受理は未実装、cost/分析も継続。T4未チェック、全体受入率据置き。

- `accounts-bin-v1` exit0/221.401秒、ログSHA `f3df1fec7c9273984693b4e05bbbe4896419309a5f3484ea972b8fac0e24fc60`。Codex accounts接続の通常bin SHA `1c8ae1ba277c46a80ac02b5a30d6a2bd431eb8ea42675509207885893cb2ac16`。未コミット別件WIPを含むため正式clean smokeではない。
- `accounts-bundle-v1` exit0/3.368秒 SHA `f76dde6bb2bce9f1ce2a6027c755a252116b0d579e80c4f9244775c0c31cd2d8`。最初の `accounts-browser-v1` exit1/22.464秒 SHA `bf6cba4d11e3a70959ade307ac80172f144bb4c5526a1722c4ffcc84442f5883` はアカウントカードの0/plan/枠名/追記/時刻までは成功したが、離脱後の通常shellで不要な照会4件を検出した。生の失敗:

```text
4 !== 0
```

- 原因はヘッダー設定enabledだけでaccount需要を有効にしていたこと。表示中tabに実agentがいる条件を加えた。修正前に失敗した同一GUIスクリプトを維持し、`accounts-bundle-v2` exit0/15.436秒 SHA `a6582dae3baba9fee217257d69e8ad3b60ccc42c642d603633679af02578d34e` で型検査/build。`accounts-browser-v2` exit0/18.452秒 SHA `32e9652505e10cbe0ff2df453a4896ede94bc68c820a01a7433feca686d30131` が成功。pane無しaccount、実0、追記、record/observation時刻、画面を離れた後の実PTY入力/出力中にaccount照会0件をprimary wireとDOMで確認した。Claude未接続範囲やT4正式受入の成功には含めない。

- `claude-intake-check-v1` exit0/111.915秒 SHA `cdeefcb8730a53768f0fca4fbacba26a90beb3a02e8137251850f26de1e94f34`: agent_usage_reportのstrict/最大line実1件、json無効protocol check、Claude受理/合成追加後のserver tests metadata成功。実server WS試験の成功ではない。
- producerの限定事前点検でsocket stdinを/proc/self/fd/0から開き直す不具合を検出。rootがsocketpairをstdinに渡した実子で `socket stdin reopen: 6 No such device or address` を再現。製品へ適用前に修正案へ差戻し。元stdinと独立pumpの物理settlementも同時点検し、既存の報告口・元command保全を確認してから適用する。

- `statusline-web-v1` exit0/18.003秒 SHA `217b89a9d0175a7c2182df187b9677146a8a39e3a0349f0108cdedb546d523ac`: candidate型検査、decoder2/adapter9/Client新1の実12件。未知の状態をnullにし、strict空引数、partial/不正応答の結果不明、local対象外を確認。未対応のhook編集・自動再開を偽装せず既存画面でdisableに限定。
- `statusline-check-v1` exit0/153.110秒 SHA `34645c52aaf05e3fc8a3cd2d56c3adc79cec7eb0baa1538c68e5816b28f68f26`: codec実2件、永続削除のpublication拒否/実削除effect実1件、producer数値/引数/Unicode実3件とserver tests metadata。新規経路の事前静的点検で入力socket再open、shell終了後のstdin pump無期限join、Unicode制御名の不一致を適用前修正した。nix fs機能だけ追加し、既存persist依存の二重追加を除いたためCargo.lock変更は不要。
- 同じ事前点検で生成後settingsの長さ不足を検出し、導入・解除とも256KiBを超す書込みを事前拒否。新規機能の上限検査として、元が上限直前の場合の無変更拒否と、利用者編集で復元後だけ上限超の場合の拒否/編集削減後の解除を実WS試験へまとめた。これらの実行は `statusline-server-v1` で継続中。既存clear/ownershipを外す変異や全面テストの重複実行は追加しない。

- `statusline-bundle-v1` exit0/4.392秒 SHA `7f7706d9abaca26bdbf1942d6d7ba4a9a0a140adcbddc4b53be8b52448107e97`。通常binは `soda` SHA `e6b29d45221e52e941090b9190e1507c9d0b196dab688c25c983d3668d2c3013`、`sodactl` SHA `99b0b75e2dbc7b4d6002875a19cf6678e7eac4fc9d0570420d2fc1b969cf8de7`。これらの固定成果物で `statusline-browser-v1` exit0/14.101秒 SHA `9cbf80136f95d5a623d67848f4be5e6958e76f74e30b3fbcab04ec754cd2e623` が成功。
- 実GUIは既存Settingsの導入→strict空要求/committed→0700控えdirectory/0600sidecar→通常bashの実前面Claude役/正式hook→実インストールcommandへquota stdin→元stdout/exit0→既存AccountCardの37%/24%とprimary account返信→同Settingsで解除→元CRLF bytes完全復元。未対応hookと自動再開のボタン無効、ページ例外0も確認。テスト用の別WSはactor起動/入力の前提だけで、表示はbrowser DOMと受信terminal_rows/account応答で判定した。配布切替前の候補であり正式clean smoke/全画素比較や他OSを成功と数えない。

- `statusline-server-v1` exit101/808.969秒 SHA `1eeb192aa1e95e2d67a6c53d31869e1a3835d3538adbdb289b4fee23b05bbbb7`: 上限修正後のserver tests metadata、json無効protocol実7件、CLI連携実2件＋実プロセス複合1件は成功。通常soda build3分49秒とserverlib test codegen7分44秒を一度実行し、account照会の実WS3件＋pane上限1件の計4件が成功した。
- 続くClaude early quota試験はactorを起動する前の `fs::copy` が失敗。生出力:

```text
agent_conversation_ws.rs:1989:42:
called `Result::unwrap()` on an `Err` value: Os { code: 26, kind: ExecutableFileBusy, message: "Text file busy" }
```

- rootが `http::agents::tests::Fixture::build_with_program` を直読し、`new()` が同じroot/claudeへcatを写して起動済みのため、試験がPythonを同じ実行中fileへ上書きしていたと確認。新試験のfixture入口だけを既存 `with_shell()` に変更し、defaultの実行ファイル名をshellに分離。製品source/受理guardは変更しない。再codegenを `claude-intake-final-v1` で実行中。
- 失敗で未実行だった対象を同じ既コンパイルbinaryから実行した `statusline-remaining-v1` exit0/0.382秒 SHA `9b76049112c49e61abda0e8d4cf9d311b24ab68a5be1b869be5b2cbd73321ec9` は実16件成功（accounts5、statusline11）。partial merge/未報告とpane退役/上限、原典span/BOM/CRLF/元不存在/空/他編集/command差替え/sidecarなし復元、ownerのreceiver離脱とdrain、実normal WS初回親なしroundtrip、生成後の256KiB上限で導入・復元の無変更拒否と余裕を作った後の復元を確認した。先のaccount上限1件は両filterで重複するためユニーク件数に加算しない。

- 最後の `claude-intake-final-v1` exit0/450.266秒 SHA `bbe09e63d9c6431b436eb5c7eea2129b0b28d28f3ac50f77d24f88670a8b59c4`: テストfixtureの入口だけ修正後、実1件成功。非peer/別run拒否、正式報告前hold、同じ実前面Claudeが会話を報告した後の実0枠採用、別session/engine・無枠報告による既確認値/時点の非更新、pane停止後の確認済みaccount維持を検証。通常製品bin・GUIと合わせ、この区切りの未解決失敗は解消した。全実行を回収し、診断用製品変更はない。
- この区切りのserver対象試験はユニーク20件（先のfilter間の1件重複は除く）。全体1672件の実行、他OS、正式配布smokeやT4正式taskcheckの成功とは数えない。T4のcost/分析/残providerとT5/T6/T7を継続する。


### アカウントコスト比較を接続中（D64、未受入）
`28e423b0` の利用枠チェックポイントを通常branchへcommit/push後、同じT4でコストの既存比較・カードのダイアログへ継続。rootが原典を直読、Sol mediumが仕様、Terra mediumが3責務の私有案を担当し、rootが適用・実行する。
- `account-cost-source-v1` exit0/29.831秒 SHA `50a8f736a57ba87a3e4c92f781d392e352d620eee8e2c0f3847b02c766e4210b`: pure/実filesystem7件。明示金額と分類・unknown差額、実0、record/cache/live、整数key順first-N、4MiB超継続でprefix金額を返さないこと、root交換で既読分を捨てることを確認。
- `account-cost-web-v1` exit0/28.599秒 SHA `4baf5daa3c094e731262440695b6ef40a0ee339a48c5b325252c8015b8d6bf0c`: candidate型検査、cost decoder/逐次loader4・既存adapter10・Client1の実15件。0と欠測/scanning、strict key、capacity retry、掲載喪失/選択失効後の旧応答非採用を確認。実serverとのGUIは未実行。
- rootの適用前点検でClaude cost取得のCodex scan依存、全account共通失効世代、Codex掲載のTTLだけの失効、DTO上限不一致を修正。Sourceの共有ラベルは返却時だけでなく蓄積中から65種に制限。別contextのSource内部点検で、不採用/置換済みの行が分類枠を消費する点を検出し、古い行をintern前に拒否し旧Costの未参照ラベルを回収した。設計上、既読fileを全sliceで再statする同時点snapshot契約は持たず、次の候補とroot/config・各読取のstill_namedを検証する。分類の一部省略を一度観測したpartialは保守的に残す。
- `account-cost-check-v1` exit0/179.178秒 SHA `5fa55b7c4d2b7b7113a8e070a621a27335ee332f25a9d2bc15275b4bc34027b0`: 修正後Source実8件、strict cost DTO実1件、cost_usd追加後の最大pane invocation実1件、CLI数値実1件、json無効protocol check、server tests metadataが成功。unit fixtureのwith_shell修正は保持した。実server試験は `account-cost-server-v1` で継続。

- `account-cost-bundle-v1` exit0/6.514秒 SHA `f2864530a551c9ae910d8410a338f3f6eb4a588b20c45ec61a30e7ed4ffcc24a`。通常のcost接続binはsoda SHA `e7f1413c0687b79056beb9f469b47e45bfacb12cfc2b3d748cb34f29f5cef917`、sodactl SHA `4633d4a3b27dc04c1c669f3ec7d7d684a343b693fc8dacf65746265323b046bb`。
- この固定成果物の `account-cost-browser-v1` exit0/12.764秒 SHA `399369cfc0318bca41e9265369f7fd7943cb3391bedb09bf9552db5e1af385d5` が成功。既存Settingsの導入、実前面Claudeの正式hook/実producerがcost14とquotaを報告、同じ会話fileの明示cost-state10から実serverで合成、既存cardダイアログ/比較の両方に14ドルを表示し、primary wireで同session1件・fixture-model10・unknown4を確認。全cost要求は厳密account_keyだけ。元stdout維持・設定解除後の元CRLF bytes復元、ページ例外0も継続確認した。期間分析、他providerのUSDや正式配布受入を成功とは数えない。

- `account-cost-server-v1` exit101/713.719秒 SHA `205486241bacfa8f7960603708b0503ff876f997cf5ba5e11f2ed0381bba43cb`: 通常bin再構築後、serverlib codegen7分27秒。実6件は成功し、coldのCodex cacheと共有2物理枠を使った同Claude keyの合流、片側close保持/最終close取消・settlement、無関係accountの世代非失効、Codex掲載のTTL非失効を確認。失敗は新しい試験のエラー文字列の期待だけだった。生出力:

```text
agent_conversation_ws.rs:1842:5:
assertion `left == right` failed
  left: String("agent_not_found")
 right: "not_found"
```

- rootが既存 `ws/conversation.rs::reject` の `Failure::NotFound => "agent_not_found"` を直読。共有のwireは変更せず、この新規期待値だけを `agent_not_found` に合わせた。`account-cost-final-v1` で該当1件を再codegen/実行し成功。
- 元の既コンパイルbinaryで未実行範囲を確認した `account-cost-remaining-v1` exit0/1.676秒 SHA `bb55f5c09f60a1f4856f431cb8115e5b3855d9400458e7cd79ab4f4574dddeff` は実9件成功。accounts全8件（先のfilterと重複あり）とcost_usd追加後の実Claude early intake1件。金額のみ報告でquota時刻/掲載を作らない、quotaのみ報告でliveを消さない、pane退役でliveのみ消す、existing部分枠/上限/mergeも確認。全体suite成功とは数えない。

- `account-cost-final-v1` exit0/413.177秒、ログSHA `f8c546134c80f3c1dc21143f4ae4741b7c2cdcfa7c8917b06a3534ba2d2807f9`。訂正した期待値を含むpane無しアカウント/実観測時刻/コストの対象1件が成功（1675件はfilter対象外）。製品コードはGUI検証時から変更なし。全体suite・正式clean smoke・T4独立点検は未実施のまま。

### T4期間・ツール分析 接続中の対象検証
- `usage-insights-web-v1` exit0/19.222秒、ログSHA `43c01f473a17da47309971cb372b8815887cfaabffa3d0e4c4e8144b1539ac18`。候補vue-tsc、strict decoder2/既存adapter11、実Client/FakeSocketの要求1件が成功（Clientの他211件はfilter対象外）。対象は画面とwire投影の型・ローカル所有・必須nullable filter・制御文字・上限。実SQLite/WS・既存Vueの実描画・正式clean smokeは未検証。

- `usage-insights-source-v1` exit0/19.636秒、ログSHA `34b313957bd87e0e05e448480577573f0039597fdc4e43df16d9cac8a4b8d68a`。release/lockedのSource・投影・serde・prefix照合の実9件が成功（他152件はfilter対象外）。3provider一巡/長Copilot header/同session複製reset/Codex追記後のproject-role-parent保持を含む。metadataの古いtimestampも最古観測へ含める小修正の照合と、SQLite/WS/実GUIは続くため、この時点でT4を完了扱いにしない。

- 古いCodex metadata/turn_contextの時刻を最古観測へ含めないと、保持期間より前を含む累計を完全と誤認し得るため、native候補を修正。`usage-insights-time-negative-v1` はfixtureのrustfmt済み文字列アンカー不一致でテスト起動前に停止（exit1/0.146秒、製品無変更）。同じ狙いの修正版fixture `usage-insights-time-negative-v2` は修正ブロックのみを外した実release testでexit101を確認し、bytes/modeを復元した。wrapper exit0/16.687秒、ログSHA `abe731ff048b4de363285c7b2efe88f5a9e8ccf861bcd0e33f2fe48de4c71fb7`。生出力:

```text
insights::project::tests::codex_metadata_and_turn_context_contribute_only_valid_times:
assertion `left == right` failed
  left: None
 right: Some(1577836800000)
NEGATIVE_EXIT 101
RESTORED_SOURCE b88119c29e68d114aa3fb93d52bdda81480b0183793a821ef08c1b11f4faffc6
```
- 修正済みの `usage-insights-source-v2` exit0/14.086秒、ログSHA `b4f245910d122bd0edb53a7440042a949a29f0bfff34ae38c662d648f91a142b` は同じ負対照対象と追記後時刻保持を含む実10件成功（他152件filter対象外）。TS原典の不具合を再現したという主張ではなく、新規Rust索引の保持境界の修正。

- `usage-insights-check-v1` exit0/159.602秒、ログSHA `a99a83978655425a7cca1eb7583d62c8f57de6f4a85a7b17ddeb39e12c55c1bd`。protocol実1件、persistのcommit関連実9件（各test binaryのfilter対象外は未実行）、no-json protocol check、server tests metadataが成功。current workspace名の一過性投影を追加した後の `usage-insights-check-v2` もmetadata成功、exit0/67.413秒、SHA `52f7ffef7cded6f274d4ea6673830d091c08e491134226a777ab36bc0c5fb2bd`。この時点のserver実unit/WSの実行は後続。
- `usage-insights-bundle-v1` exit0/2.562秒、SHA `73ea8cc2dbec434beefb883980871eb2a0f5c86ae39d0c4e6642492726388203`。通常soda SHA `ef6f8306cdd26102de145dca441a4acfa05c20a5bee0bd8ce18b72a6842b7d6d` を用いた候補GUI。
- `usage-insights-browser-v1` は合計305/前期間100/direct tools2/errors1を実UIとブラウザの実wireで確認した後、既存label内にoption文字列も含まれるため種類selectのexact labelが一致せず停止。exit1/47.330秒、SHA `f4982c5fb502905d92ede76aac56911d254b2211ce23bd5334e97bc932f44790`。rootがDOM診断と実画像を確認し、製品は変更せずprivate fixtureの選択要素だけをform内のlabel/selectへ合わせた。内訳はdetailsを実際に開いて可視性も確認する。

- `usage-insights-browser-v2` exit0/23.109秒、ログSHA `5e12e45d9d44b44298a57f5ae1da30affd1ca247c5b3c623a44793c4f0f416cc`。上記と同じ通常soda/候補bundleで、元の概要・期間/種類フィルター・親子/ツール画面を使用。実3provider合計305/前期間100/種類3/セッション短名、Claude絞込み130、detailsを開いたBash/reviewの実表示、JSON保存130、実file追記145を確認。実サーバーreply145をmethod/id一致で1件だけ保持→base離脱→そのまま解放し追加照会0、再入して新しい実記録327を描画、DB内の秘匿本文/command・絶対projectパス不存在、ページ例外0も成功した。
- `usage-insights-server-v1` は通常soda build3分48秒を完了した後、serverlibのcodegen途中で外側コマンドがSIGTERM相当のexit143となった。ラッパーのfinal JSON receipt/テスト起動行/実テスト結果はなく、原因は未確定。rootが当該cargo/rustc残存なしを確認した。テストを通過扱いにしない。同じ既存release targetで `usage-insights-server-v2` を開始し、通常bin buildとserverlibを別runへ分ける。
- 再実行前に、保持床は at<=floor を除外することをSourceの最古観測sentinelにも揃え、floor一致を完全prefixと誤認しない小変更と境界pure testを追加した。GUI上の上記normalbinはこの境界変更前の固定成果物であり、境界はSource対象試験で別途確認する。

- `usage-insights-server-v2` exit0/488.360秒、ログSHA `e7d9af95174bb2d09fe06e249738e5fcadfdea992059114e1033f7a66733be47`。Sourceの床境界修正を含む実11件と、serverlibの実7件が成功。serverは通常の実SQLiteで再起動/同response成分max、Read/Skill分類とnested実行推定の分母分離、累計照合予算超過後の明示応答・直接tool保持、UTCとNY夏時間の重複時刻/未知zone拒否、実通常WSからの索引と本文パス非保持を確認した。別WSの利用枠を維持したまま取得中のWS切断→worker終了/共有枠回復→再取得、0700/0600、適格SQLiteコピーへのsymlink/hardlink拒否と外側bytes不変も実確認した。他1676server件はfilter対象外。hot journal回復・COMMIT前後FULL/受理後取消の専用境界は未検証のまま。
- 元Vueがreportタブへ渡していた成功済み分析条件を、candidateの一括非表示watchが消していたため、同じdashboard・可視・機器/物理接続が現行のタブ切替だけに限って継承を戻した。条件draft編集や本当の離脱は選択自体を破棄する。`usage-insights-web-v2` exit0/104.966秒、ログSHA `096bd21a94ecb8c67c84d5ffd6a9daf4c443bacee63c64aa763aa602463d8a89` はvue-tsc/対象13件/bundle成功。reportの実モデル入力へ条件が渡ることは次の生成接続で確認し、この段階では生成APIの受入を主張しない。

- `usage-insights-final-v1` は最終通常sodaのbuild3分29秒を完了したが、追加したreportタブから戻る新fixtureで、戻った直後の未完走の集計に追記し、1回の継続がすべての種類を再読するとの誤った前提で停止した。exit1/252.597秒、ログSHA `bc0b1335059c6808ce58b63eea73f964673127944f2d6e8cd76bdaac9a5a0830`。実wireはClaude130で継続中→完走を示し、ページ例外0。製品を変えず、概要へ戻った後の新しいbrowser request/replyの完走とDOM「読取済み」を待ってから追記するようfixtureを修正した。
- 同じ最終soda SHA `78df2c2eaf29444da6969a739b6e71b2dbe249f940ba484c96488c6b6da56ff8` と最終bundleでの `usage-insights-final-gui-v2` exit0/21.203秒、ログSHA `45b682f326b1160811094534bf5ad1e26d41bf4508060251e2f7c6e26b76af3e` が成功。既存概要/種類/親子・ツール/JSON/追記/実late replyの全代表に加え、reportタブへ移ってモデル生成0→概要へ戻る操作を確認した。最後のholdは実server replyの `collecting:true` をassertし、離脱後に解放しても後続pollがないこと、再入327の新データを確認した。生成APIへの選択条件と実モデル入力の確認は後続のreport接続、正式clean smoke/全画素/他OS・remote/全T4taskcheckは継続。

### D66 エージェント分析生成の接続（結合中）

- `usage-analysis-web-v1` exit0/18.110秒、ログSHA `ff2ba075d5e13435321e97bd3b3cf1d715fb870500e401727fcfc8152f1a2948`。vue-tscとcandidate実13件が成功。最後のClient filterは名前不一致で213件すべて対象外であり成功件数に含めない。正しい名前での`usage-analysis-client-v1` exit0/3.371秒、ログSHA `20a4b57c83a6d14e0ec772fd43a6047e7e7fd22c95672b45052c816ffe6a7699`で実1件の同socket取消・再送なしを確認（212件対象外）。この後、report wireのmodel上限をUIに合わせ200から100へ修正したためdecoder対象を再確認する。
- `usage-analysis-domain-v1` exit0/50.822秒、ログSHA `1071f5ebd14bc9d744bf03e581cc71ed5eff7149badf4e35df428eecb2de3675`。protocol実3件でclosed request/実引用だけの採点/無効assessmentとfresh平文出力を確認、Source実3件で確定行・注入除外・UTF-16・最新不正Todoの旧値非復活・Copilot既存投影を確認。serverの収集/生成/通常WSと実ブラウザは未結合で、T4受入と進捗は変更しない。
- model上限100へ補正後の`usage-analysis-decoder-v2` exit0/1.565秒、ログSHA `0fc8785cdf8f5785443bffc4e5204ad4fa719625bfafda0d7dddf82ca124c29b`で対象1件成功。Reply側の整数・比率・USD・時刻・modelをWeb上限へ揃えた`usage-analysis-protocol-v2` exit0/27.072秒、ログSHA `bc6ed3fb34ce7718bf5acc13afb70d98a279cc9e2a17b9a6c7e20b6f50429e35`でprotocol実4件成功。
- server統合の`usage-analysis-check-v1` exit0/88.109秒、ログSHA `8ac23cdf02a6b18e478e3dc57880ab49082de1ed009d4b3779dd2a45de79c175`と、workspace失効通知・期限/C0・会話切替試験を追加後の`usage-analysis-check-v2` exit0/71.735秒、ログSHA `d8b4230757f102e9857713727905265df656e488ecb8827b1c0fb564e142a9f1`でserver本体・試験のmetadata検査が成功。C0除去は原典と同じくCR/tab/NLを保持する。アカウント資料はkeyを除き未価格件数とmodel/effort内訳を同じ採用範囲で渡す。
- `usage-analysis-server-v1` exit101/483.660秒、ログSHA `390060afa9264b74c745b9219773c92c4fd9ef0b297dfe63812dc76f51308a2f`。8分01秒で生成したserverlibの実WS試験は、取消・外部socket拒否・子終了の後の再生成がcapacityとなり停止した。OS子終了はowned operationの後処理・予約返却より早いため、試験で既存report admissionが返るまで待ち、その後に次の明示要求を出すよう修正した。所有を早めに捨てる製品修正は行わない。
- 同じ生成済binaryを用いた`usage-analysis-remaining-v1` exit0/0.946秒、ログSHA `95c433d5f54b52a6c3113e883b0080f57f9a7bab85bdb891314a334247d78952`で、report純粋処理実4件と既存の要約実子孫終了までの枠保持・物理読取完了までの予約保持各1件が成功。失敗した新WS試験の成功には数えない。
- `usage-analysis-server-v2` exit0/513.199秒、ログSHA `686a53f472dbfc02e7d5a4f6d23a5635c6a04bf4fdacb9ba3226c9fc91367f3a`。metadata検査と新WS実1件（serverlib再生成7分17秒、試験1.00秒）が成功。未対応/不正provider分類、同socket取消・他socket拒否、子と孫終了後の予約返却→明示再生成、同runでA→Bの会話報告へ切替→旧要求はerrorのみ・子孫終了を確認。他1687件は対象外。再試験前に、USD未価格でも実セッション件数があるアカウントは資料と判定するようno-data条件も補正した（未価格のみの単独生成の実ブラウザは別途未検証）。
- 最終Web `usage-analysis-bundle-v1` exit0/15.989秒、ログSHA `5f1724cfbc6293208ebc859093d1b6225c7cff5964cf575db4cb242338b11c6f`でtypeと候補bundle成功。通常soda `usage-analysis-build-v1` exit0/236.827秒、ログSHA `c5252622d4290fd5f4df921862f22dbbfb75fcf88ba9d458b5f066a23113dbb2`、binary SHA `64f10ef2751a979daee56a93e5c554c857a149d0b0b4aa3d229e56d5da78c9b6`を使用した。
- `usage-analysis-browser-v1` exit0/29.649秒、ログSHA `2c826b2849eff12ea25d782d1da6db1a25b78e0459e37474b0286243f2fa0ad6`。隔離した実server/PTY/CLIで、概要の130 tokens→Claude絞込→分析タブを操作し、モデル0回から明示1回だけのfresh生成、期間・timezone・model資料と実promptの一致、実引用だけscore3/捏造引用null、旧作業sessionのresumeなし/隔離cwd/引継ぎ環境なし、既存カードとCSP付きHTML保存を確認した。2回目は実hang CLIの親子PIDを捕捉して画面離脱→同socket request ID取消→両PID終了を確認、ページ例外0。数値索引と会話資料は実fixture、生成先CLIだけ制御fixtureであり実資格情報・実モデルは未使用。
- D66は候補のローカルClaude/Codex生成と3種の資料読取りの限定接続であり、他provider runner・remote・自動要約・T4全体独立点検・配布切替・正式別worktree smoke・全画素/他OSの受入は継続する。固定原典との残差（自動更新checkboxが生成につながらない点とprovider別の未接続）をprivate `next-t4-remaining/FACTS.md`へ棚卸しし、完了に算入しない。

### D67 会話終了時の自動要約（検証・修正中）

既存Vueの設定を共有CASへ結び、Claudeの同一prompt/session/実前面と既存Codex完了確認から既存の生成処理へ接続する。候補確認であり、正式T4受入・全体進捗は変更しない。

- `auto-summary-web-v1` exit2/12.947秒、ログSHA `ea6a8382afc659a19b690b5196013d96310cc1d36c31b59a097024a3dfa77999`。
- `auto-summary-web-v2` exit0/33.445秒、ログSHA `5e232b90067ce24fc12b3f399a6683d321c3398a553ce7f8d63416a73d6500e3`。
- `auto-summary-hooks-v1` exit0/129.032秒、ログSHA `bf9aa2e7765ca85f8516c5fafd1276c7274820792241b9bf28b4a7c401f4fea9`。
- `auto-summary-check-v1` exit0/86.665秒、ログSHA `00a0466d4f85f7d6039a10bd54f32ac3290fec4bb1b97e5a13e6f437a9b8e4be`。
- `auto-summary-bundle-v1` exit0/3.876秒、ログSHA `43e924880416fe586c1a64ae735db0de7f3290e63b372ad93e3c5609d6cb7ad7`。
- `auto-summary-build-v1` exit0/355.481秒、ログSHA `a76c77a30c8dfb5c4ed639d7eb818fd95c343241eacee180b447a74febd24ef3`。
- `auto-summary-native-type-v1` exit2/37.03秒、ログSHA `0097922b99dc2e171c408ca3c041aa35fa74a4d35f76701c9bf4e35d01c3d562`。
- `auto-summary-native-target-type-v1` exit2/1.657秒、ログSHA `3d19772ac246784e059b4bae8ab4ca14d8a98b6f71d7cb761e3cf47f5b7e8708`。
- `auto-summary-native-target-type-v2` exit0/3.814秒、ログSHA `55b05a13f3bbe487aa37bf9fda40826b61172240dd62a9d1a5c1bd9a3a30c7c4`。
- `auto-summary-browser-v1` exit1/95.002秒、ログSHA `424f8db40c9e1838291eaf5463a10f248bc374881b637c07d866547d7807d82c`。
- `auto-summary-browser-v2` exit1/76.047秒、ログSHA `b3a8917a61af5f2027ad60f0e99dccde276148b68abfda61c9766055459d1db9`。

Web v1は新試験のeffort型拡大で停止。明示型を付けたv2はcandidate型検査とStore1/Client3件成功。hooksはprotocol2/CLI1件成功。server checkはmetadata検査でありserver unit実行とは数えない。bundleと最終通常CLI/server buildは成功。通常soda SHA `f07b5e4714041a8025473bcd1d4b9cb91be5c0288710720f391b094c1e3c54c0`、CLI SHA `0fb0f860a9bcf780766f95fd5e88bb61c6592bd98be5950e07d660c116d09e39`。

既定Web型検査はadoptedのpath設定/ES設定と別件WorkspaceOrganizationのエラーがあり失敗。基準branch未実行のため、すべて既存不具合とは断定しない。所有ConversationSummaryだけの私有configはtypes解決で失敗後、絶対types参照へ修正したv2で成功。

実GUI v1は全browser context閉鎖中の初回生成、再接続cache1、off/再enable後の旧Stop非生成、別prompt非生成→正しいStop生成、working Stop非生成→後続idle Stop(active=true)生成まで確認。4回目のhang生成が起動せず、off取消・cache3保持は未検証。v2はcache3をDOMで確認する前提を追加したが、2回目の起動待ちで失敗。fixtureのhookコマンドは終了0だった。ただしhook CLIは失敗時も無出力・終了0なので、これはサーバー受付成功の証拠ではない。共有観測枠の着手前Busyを完了検出が再試行せず失う静的問題を発見し、段階別の原因確認と限定修正を継続する。GUI全体は未通過。


- 一時診断build `auto-summary-trace-build-v1` exit0/201.264秒、SHA `bf5db453eedf46a699a4c2f42b6115b15aff87d458469d05ddc64b7f00a05e0f`。この配布物には段階別の私有診断出力があり、最終配布候補とは別。実GUI `auto-summary-browser-v3` exit0/64.221秒、SHA `2a441e664a15a14237693d7eb498e65175dadac80ae1e89f0bef464acf10f83b` は全代表を通過し、生成中off→実子孫PID終了・cache3保持まで確認。間欠障害解消の証明にはしない。
- 追加の `auto-summary-browser-v4` exit1/80.737秒、SHA `eaf5e0b6d7c85bb1fe173585e0b9a6e7c52733073c7301440730a78f0f20bb4f` は3回目待ちで停止。実traceで同prompt/前面proof/Stop照合/観測受付まで成功→owner `begin` が `Busy`→完了確認破棄を特定した。ownerはpending観測またはRUN_INTERVAL内なら物理capture前にBusyを返すため、この明示拒否に限った期限内再試行を修正対象とする。まだ読取りを始めていないBusyと、受理済物理処理の再実行を区別する。一時診断3ファイルは実行終了後に元bytesへ戻した。

修正前GUI v4の生出力（上記ログ抜粋）:

```text
FIXTURE action 13 Stop idle
D67TRACE stop proof yes
D67TRACE stop candidate yes
D67TRACE stop matched enabled
D67TRACE completion admission ok
D67TRACE completion owner error Busy
D67TRACE completion image not confirmed
D67TRACE completion settle failed
ExpectError: expect(received).toBe(expected) // Object.is equality

Expected: 3
Received: 2
```

- `auto-summary-final-build-v1` exit0/290.893秒、SHA `d7be216f9a8483859130ea8b77b87919c3085c2712a788c499590ea8ee273a4f`。D68の明示物理開始前Busyを100ms・元期限内で再試行する型差分とHubをmetadata検査後、診断出力のない通常sodaへbuildした。binary SHA `822fafaa3e53bd6406adfc3ccac6adce32b584207f1f7acbb20eea5f3513dcb7`。CLI/候補assetsは前述の固定成果物を維持。
- `auto-summary-browser-v5` exit0/88.918秒、SHA `8168dabc81cc8ef0f20ec6043898f043bcb199288c1eda8c63fa55395369c93c`。修正前に失敗した同一不変fixture `check-auto-summary-v4.mjs` を上記通常sodaで再実行して成功。全browser contextなし生成1回、重複0/無効0/古いoff Stop0/別prompt0、正しいStop生成、working Stop0→後続idle active Stop生成、生成中off→実親子PID終了、既存GUIでcache3保持、続く12連続turnの生成起動を確認（保存結果のDOM確認はcache3まで）。ページ例外0、実モデル/実資格情報は使わない。画像・待機が変わった場合の一般再実行は追加していない。後から追加したowner混雑unit testだけはこの通常binの対象外（cfg test）であり、サーバー対象試験で実行する。

- `auto-summary-server-v1` exit101/621.512秒、SHA `e4287969fc5f5c993bc094c43abd44929c1930337b17c8db9f3c6dcdf521cbe6`。最終metadata検査後、既存release targetでserverlibを8分57秒で一度だけ生成。候補保持1件と実2枠保持→解放/同pane物理読取保持→解放の各1件が成功し、元の1500ms期限内に完了確認できた。設定4件のうち3件成功、clear試験はStateFiles::openでInvalidStateとなり後続は未実行。
- rootが現行tempfile 3.27.0のlocal sourceとServerLeaseを確認。既存clear試験のtempfile::tempdirはumask依存の権限で作られる一方、StateFilesは対象ディレクトリ自体の0700を要求する。親TMPDIRの0700だけではこの試験条件を満たさない。製品やtest sourceを変えず、同じ生成済serverlib binaryを私有環境かつumask077で起動した `auto-summary-server-remaining-v1` はexit0/1.762秒、SHA `e1586972de96980d106521777eca1e1c077df72e5d6ed56e6579f4086299a7b2`。設定4件すべて、既存の実子孫終了までの枠保持・物理読取終了までの予約保持各1件、既存CLIのCodex Stop相関/大入力と実pipe各1件が成功した。serverの対象は重複を除き9件であり、全1692件を実行したものではない。Codexフック自体の既存振舞いと共有完了確認はこれらの対象で確認し、Codexから自動要約生成までの実ブラウザや他provider/remote・正式配布は別途残す。

### D69 Copilotの過去会話の検索・再開（候補接続）

- rootが固定原典のConversationService.sessions、ExtraAgentRecordsの通常ディレクトリと本文判定、conversationResumeArgsと実surface呼出、元PastSessionsを直接照合した。既存ReportedEngine・ファイル検証・本文抽出・launch・履歴ownerへ接続し、画面とCSSは既存のまま。D70により重複する新server WS試験は追加せず、実GUIを結合代表とする。
- `copilot-history-check-v1` exit0/196.897秒、SHA `55a4dd443e48ad6d401991b81e12965444f57db834dc702d0d864f2e57b7bbea`。protocol履歴5件、Source履歴10件、header4件、Copilot19件（上記と重複あり）、tasks固定再開1件、management-client厳密decode1件が成功。その後のserver --testsはmetadataのみ成功し、server unitの実行とは数えない。実UID/私有HOME・短いTMPDIR/umask077、既存release targetを使用。nil・短縮・flag風ID、混在一覧、親メッセージ、cwd欠測、先頭session照合、保持ファイルの置換検出、候補301件の上限とpartialを確認。
- `copilot-history-web-v1` exit0/26.839秒、SHA `078ba9ad331b82aac2e5386805297a39b055c01ee0f6f070263db7dc9348dc87`。candidate vue-tsc、既存履歴controller5件とdecoder2件が成功。Copilot UUIDは大文字を含め表記保持、通常core IDは既存契約のまま。`copilot-history-bundle-v1` exit0/7.938秒、SHA `cdec89d14b0ef85ed9d49f9fab5300a1bfd2d422262a09c3a5a3e52762e029a5`で所有する既存別履歴componentだけの型検査、候補bundle、私有GUI scriptの構文検査が成功。既定Web入口全体の型検査成功とは主張しない。
- `copilot-history-build-v1` exit0/286.499秒、SHA `94a96230dc49d2842816cd7d439db3702d9ac78b5e2f5eb0936beba25b8673b3`。通常CLI45.92秒、通常soda3分59秒で生成。soda SHA `566f10b8eeab4894d698e0ffc2bcc34e87e0f6b2aa0710f63db22e4ebfa320c0`、CLI SHA `6b65b409f81123416fc9e7b352a1f3c8e26608c642bf29134a35cdf730a5a1ea`を固定して使用した。
- `copilot-history-browser-v1` exit0/10.607秒、SHA `4cf1124b1b8288e9f7b37bc359d3df724ca762b92bed7d3ac11622081a9fd4bb`。隔離した実server/既存Vue/実WS/PTYで混在一覧、Copilot選択・title/UUID/cwd検索と該当なし、一覧取得後に記録を削除→errorだけ・起動0件、別記録の明示再開1回を確認。実子のargv [--resume, UUID]・cwd・pane/run、既存source run維持、新tab/pane実配置、browserの子ACK/可視focus/実入力後の出力、ページ例外0が成功。会話fileと起動先CLIは制御fixtureで、実資格情報や実Copilotモデルは使わない。
- Linuxローカルの候補確認であり、他provider/remote・TUIの実画面操作・正式T4独立点検・配布切替・別worktree smoke/全画素/最終レビューは継続。全体受入率は変更しない。

## T5 質問・成果物の候補接続（D71）

対象HEAD `fbd65d4e` からの所有差分。rootが固定原典AskController/AskDialog/AskViewerを直接読み、mediaUrlは原典とcmp一致。同梱widgetは無改変。既存の質問queue・フォーム・外枠を採用し、current APIと既存隔離frameへ接続した。以下は候補確認でありT5全体/正式配布/画素一致の受入ではない。別件11WIPを含む通常binで、clean worktree smokeではない。

- `ask-adoption-web-v1`: 候補vue-tsc成功後、Vitestのcandidate rootがtestsディレクトリと異なり対象無しでexit1。v2はroot引数挿入位置のfixtureミスでconfig読込前失敗。製品変更なしで実行引数を訂正。
- `ask-adoption-web-v3`: exit0、6.041秒、log SHA `905df85e21b8674ad43cf9ed7c4f52298c953bde3039d1dd065f636f59deca36`。controller8/projection3/frame1、Clientの同socket質問6、既存pane-questions15/question-screen6の計39件成功。entry保持、遅い読取退役、一覧消失後の既知ACK、媒体chunk、送信前取消、不明のtombstone、媒体失効時の非取消、入力配列不変を確認。
- `ask-adoption-bundle-v1`: exit0、15.161秒、log SHA `c58cbc8cff42d33a0d89a9fbc5c1906c71637a3e94159bb9990eddfc80607c87`。所有AskDialogと新規試験を直接includeした型検査、981moduleの候補bundle、GUI script構文が成功。
- `ask-adoption-build-v1`: `cargo build --release --locked -p sodashitsu-server --bin soda`、exit0、214.929秒、log SHA `c8a7580223aa6be60f35c131554a2e1cfa9e139e90639fadb2410668afff1fd7`。Rust runtimeの変更はなく、include資産bootstrap更新の通常bin再生成。soda SHA `6e8ad3c8b6a978892ec4a08da3cfe2bb312944eb036021f1f79554e52370687c`、sodactlは前チェックポイントの `6b65b409f81123416fc9e7b352a1f3c8e26608c642bf29134a35cdf730a5a1ea` を再用。
- `ask-adoption-browser-v1/v2`: 実画面でコードのtagをcodeと推測したfixtureと、edit textarea/補足textareaの曖昧selectorで失敗。実widgetの`pre.code`とlabelを読んでfixtureだけ訂正。製品修正・再buildなし。v1 log SHA `ad628ccbcff37b194b25ba9b9a6173111bde39c15e4f5668a775d67dac6a612e`、v2 `a275b1779f3bb04d3e6ca71c9523ca5d8fca20d943f0bbd0c33f53cde322b7f3`。退行ではない。
- `ask-adoption-browser-v3`: exit0、31.618秒、log SHA `3aaee30023f0dfd9d32203831567bad68b28b109c4e228e24c46f4fafb66f87a`。private0700 state/HOMEと実server/WS/PTY/CLI、実native /ask-view資産とCSPを通して確認。6形式/条件/画像/実音声ボタン/コード、Other衝突の非送信と空Other+通常選択、任意single省略、singleだけの補足、512KiB超UTF8Markdownの複数実readと表示中の回答無効、HTML sandbox、frame内Ctrl+Enter/Escで親focusのみ、navigation失敗でも非取消・親ボタンの取消1回、reload後の有効質問と取消を確認。回答5件/取消2件、pageerror0。

ログと実行argv/exitは `.git/aidev-notification-fixtures/local-work-inspection-primary/<label>.log` と同名receiptを参照。GUI私有fixtureは `next-ask-gui/check-ask.mjs`、最終結果 `/tmp/soda-ask-browser-A5pjPA/result.json`。正式T5独立点検、全画素比較、機器切替/遠隔と配布入口は継続する。

## T5 通知・履歴の候補接続（D72/D73、限定検証）

対象HEAD `4598c074` からの所有Web差分。rootが固定原典の通知controller/store、Bell/History/WorkSummary/Toastの制御、native Notice/Screen/Delivery/History/Summariesとprepare/confirm、server既存inboxを直接照合した。旧agentの連番による通知検知と旧wireを外し、UUID/run/current通知を元画面へ渡す。原典の表示・案内・音・OS API・queue helperを再用し、履歴の形式はnative Noticeだけにする。未使用の旧judged store APIは削除した。

- `notification-inbox-client-v1`: pure通知13/delivery9/history1/summary4の27件成功後、新Client試験が非同期receive前にassertして失敗。fixtureに既存tickを追加した `notification-inbox-client-v2` はClient対象3件成功、exit0/3.311秒、SHA `a65e0715d27c812ce552cd001e21377391118f2c2fdbf25720fcf5f11a786b8b`。v1全体SHA `384ffc9d6551578c723f59b6034d5f15a8b684a2e85932b7dcd96601798728e5`。
- `notification-controller-v1`: controller3/store1とScreenの既知receipt1が成功、exit0/3.325秒、SHA `8df91fdd92b6dbe1f260a97ce7107023ee179ce71d10dc8116cc594196d2e7aa`。初回基準線・一時待機・失敗時route保持、要約失効のOS取消、live消失後の既知応答を確認。
- `notification-integration-web-v1`: 候補と直接所有component/試験の型、open3/既存terminal bridge5が成功、exit0/23.812秒、SHA `09296ab2c81622ae9f264e8c234c7ad9bb5e5f1d570940e415b93f7fd9bb542d`。
- `notification-receipt-negative-v1`: Screenで受理済みreceiptを捨てる箇所だけ一時的に戻し、同じ単体が実際に失敗。source bytesを元通りに復元しSHA `ff22b1609aa2e13fbb0eaae26f58a13874542d2180f373386b8a4bed4d01f788` を確認後、同じ正例が成功。run自体exit0/1.397秒、SHA `4cb8f6d748b813fc8a8e42636f051f5af0200d25799fca479415f5fcf066d34b`。失敗の生出力抜粋:

```text
FAIL tests/notifications.test.ts > notification screen > retains a known decision receipt after the live row disappears first
AssertionError: expected undefined to deeply equal { revision: 2n, record: { …(7) } }
```

- `notification-bundle-v1`: 983moduleの候補bundleとGUI構文成功、exit0/3.530秒、SHA `787044856656e409238b349863da29be6b3709992abaced0a852bb296ee331ec`。
- `notification-browser-v1`: 通知とOS許可案内を同じsticky selectorで数えたfixtureが失敗。実画面で確認し［移動］付き通知だけに限定。製品変更なし。exit1/26.181秒、SHA `2c7659a4f2ce71f4853ccdfe8890e9b5c20be2bac0071c4ab5eb1add3c61fe20`。
- `notification-browser-v2`: hidden通知先のprepaintでACKが出ず切離しに失敗。通常Registryが指定するxterm `allowProposedApi:true` が一時rendererに無かった。NativeDisplayが読むunicode APIを実packageで直接確認し、falseでは下記エラー、trueではregisterがfunctionだった。Clientのrender失敗時の保護を弱めず、renderer初期化を修正。exit1/64.729秒、SHA `2bea654b30beb26a9a30ae905e91d7bfbec4ad97826bfdf86812ea178ae319a5`。

```text
false You must set the allowProposedApi option to true to use proposed API
true function
```

- `notification-integration-web-v2`: 上記rendererと削除後のフォーカス、未使用store APIの整理後、候補/所有型、controller/store/openの7件、bundle/GUI構文が成功。exit0/32.008秒、SHA `30aa38a9530a7de48d1c08f1437086ca39526c3e225b0face707055441ba2fb5`。
- `notification-browser-v3`: 二つ目のbrowserの履歴削除後focusで失敗。wireで共有resolved pushが実RPCの既知receiptより先に届き、Client.updateDecisionが現在UIの失効を使ってreceiptをstale_connectionにしていたことを確認。exit1/49.681秒、SHA `37164e56d59addaf9506d1e241502291a57e6bd81c432801905b0f602337661f`。
- `notification-client-receipt-negative-v1`: 同じ順序を単体で再現して修正前に失敗。exit1/2.300秒、SHA `fce9eb495164c034fa4beca3cb28dea94a23f05244005d9016ce0a1251d6d470`。生出力抜粋:

```text
FAIL tests/client.test.ts > notification requests on the management socket > retains a sent decision receipt after a shared push retires its UI owner
AssertionError: promise rejected "Error: stale_connection { code: 'sta…' }" instead of resolving
Caused by: Error: stale_connection
Client.receive src/client.ts:724:65
```

送信直前は元のcurrentと物理接続を確認し、送信済み結果の読取は捕捉した物理接続で追跡するよう修正した。Screen/controllerで元selectionとreceipt identityを再確認し、新しい選択へ副作用を適用しない。`notification-client-receipt-positive-v1` は同じ負対照を含むClient対象4件、候補型、最終983module bundleが成功。exit0/18.428秒、SHA `fce96d8419ef84a1e7788b87a28425664369751d8e22bc262ef70af59e3d0724`。

ログ/argv/exitは `.git/aidev-notification-fixtures/local-work-inspection-primary/<label>.log` と同名receipt、GUIは `next-native-notification-gui/check-notifications.mjs`。Rust runtime/assetsは無変更なのでD71の通常soda/CLIを再用し、server全量再buildを繰り返していない。正式T5点検・T7配布/画素比較、OS通知の実機観測と遠隔は未受入。

通知の最終限定検証:

- `notification-browser-v4`: 削除後focusは成功。その後、準備用ACKとDOM focusだけを移動完了と見なし、完了前にキーを送ったfixtureが失敗。trusted入力により未完了の移動が退役した。fixtureを実resolved receipt待ちへ直し、製品の失効検査は維持。exit1/54.206秒、SHA `a464d16139765e7c9d4f9da7855e65baa52855f021225202b6f7a55aca5780e9`。
- `notification-browser-v5`: 二browserのdefer/resolved、削除後focus、別workspaceでの通知/要約表示→設定offで退役/非保存、共有zoomを変えないtoast移動→同runの入力を確認。exit0/24.759秒、SHA `092bfb1e5601c2a9e154d64e7ee9406d7ebd17d926142495a89c3b1b3c0c753e`。
- `notification-browser-v6`: 履歴ダイアログの［移動］という別経路を追加し、実confirm成功後の描画引継ぎが未完了のまま失敗。元focusを守るmodalでは対象が非activeで、既存Client.viewはactiveだけを引き継ぐためだった。exit1/62.370秒、SHA `7fa1273115e5259d2dc6462dc582ab48c499280dd24b06255528a42ad6e30b47`。失敗生出力抜粋:

```text
ExpectError: expect(received).toBe(expected) // Object.is equality
Expected: true
Received: false
Call Log:
- Timeout 15000ms exceeded while waiting on the predicate
```

既存paintGraphPaneを再用する限定handover完了メソッドを追加。実socket/entry/hand-over/run/currentと可視性を照合し、実描画後に捕捉したhand-overだけを解放する。inputのactiveは変更せず、modalの焦点を維持する。`notification-modal-web-v1` は非activeの実FakeSocket描画→入力拒否→通常activeへ移った後の入力と、描画中の失効の2件、候補型・最終bundleが成功。exit0/17.650秒、SHA `d6cdf40870a1787b96d8dd083411c25f2f10a558738c6df79e9630f0b4daf9d1`。

`notification-browser-v7` は同じfixtureで修正後成功。exit0/31.192秒、SHA `fb543d26a90fc7e9bde71f85610ca4df18cf19661d8cd7c61da6abbf94059d07`。v5の経路に加え、履歴modal内の移動→同じ通知の実resolved応答→modal閉鎖・自動focus→同runのHISTORY_TARGET_INPUTを実PTYで確認。pageerror0。結果 `/tmp/soda-notification-browser-eP9G17/result.json`。fixture最終SHA `10ba23a897377516b061f71e5f7d3d6c59c6ba1e9cde32a927ef8d213d77131e`。

このチェックポイントの対象単体は重複を除き46件。接続・通知判断・要約元の変更に対する失効は対象単体で確認し、遅い実server応答と別操作が競合するstale focusを決定的に注入するGUIは未実施。OS/音の実機と全画素比較、遠隔、T5全体の独立点検・正式配布は継続する。


## T5継続：拡張管理（D74、検証中）

基準HEAD `d7f7cdf9` にrootが一次照合した候補を適用。元からの11件のworkspace編成WIPは保持・対象外。原典の設定/承認CSSは私有候補で完全一致を確認したが、正式な画素比較は未実施。

- `extension-backend-v1`: `cargo test --release --locked -p sodashitsu-extension-host --features controller --lib` 56件、`--test approval_store` 9件成功（実LockLeaseを保持中に別判断へ置換するCAS、denied.previousの有無を含むwhole-record識別）。`cargo check --release --locked -p sodashitsu-server --tests` も成功。実UID、私有HOME/state、短いTMPDIR、umask077。exit0/111.955秒、ログSHA `643bedbe09ea16cc7a787b327377a25e1c266820e752a2c692d6897bdd669d9b`、`.git/aidev-notification-fixtures/local-work-inspection-primary/extension-backend-v1.log`。server側のcatalog budget/journalテストは型検査のみで、実行済みには数えない。
- ログ201行の負対照 `extension-log-negative-v1`: 既存ログ境界試験に200確定行＋未完1行の受理を求め、修正前decoderで狙った1件が失敗。ラッパーexit0、内部Vitest exit1/2.601秒、ログSHA `cbee94a61b9d9414bbfeb3d8db351970b6efeb16778532465467448a791c706e`。一時変更した試験をfinallyで元bytesへ戻した（SHA `290f8d5905f3daed1c8718ca9b6fa536d902dcad9283f014062339e22489dab9`）。

修正前の生出力（同ログ）:

```text
FAIL tests/extensions.test.ts > current extension responses > accepts maximum bounded logs with multibyte text and rejects excess bytes or lines
Error: invalid current protocol
 ❯ fail src/extensions.ts:27:31
 ❯ list src/extensions.ts:31:119
 ❯ extensionLog src/extensions.ts:114:41
 ❯ tests/extensions.test.ts:57:12
Test Files 1 failed (1)
Tests 1 failed | 8 skipped (9)
negative_test_exit 1
```

Webの型/対象単体、修正後の201行受理、実serverと候補Vueによる承認・入切・inactive履歴削除・応答喪失後の単一操作照会はこれから確認する。パッケージ枠、表示面/ツール、T5全体独立点検と正式受入は継続する。

### D74：既存管理画面の限定確認完了

- `extension-web-v1` のDTO10件とClient拡張HTTP8件は成功（ログ201行受理・202行拒否を含む）。続くcontroller実行はrootのconfig名の誤指定で停止、未実行を成功に含めない。`extension-web-v2` はcontroller1件成功後、lastExit.reasonの型がstringである不整合を検出。実decoderの6literalとDTOを揃えた `extension-web-v3` は型/bundle成功。
- 結果保持の補完後 `extension-result-web-v1` はcontroller3件成功（ダイアログ所有の変更後も同UUIDを追う、terminal effect/cleanup保持とsession破棄、reload結果不明を再送しない）。Vue型検査がclosure内のnullable infoを指摘し、optional accessへ修正。`extension-result-web-v2` 型/bundle成功、exit0/16.355秒、ログSHA `8449171da76ae0549c63b31f510e9e496f39f60d0e8c26a85582f02dba9ffa87`。対象Web単体は重複を除き21件。
- `extension-build-v1`: server release/locked通常binary生成成功、exit0/231.832秒、ログSHA `770ac14ba53ee8ff78873e0e6c74074990b95f94ced1b484deed2ecde6c82be8`。soda SHA `ab5607f20860784723658e1ef2c68979249b63d3185bb15aa2528adc3581b58a`。元からのWIPを含む通常targetであり、clean正式smokeではない。
- 実GUI v1はfixtureが承認ボタンの待機をaria-disabledで判定して停止した。原典はnative disabledを使うため、fixtureだけtoBeDisabled/Enabledへ訂正。v2は全操作成功（exit0/12.415秒、SHA `0c251e95f86322a153a2e2d1ff8385dda304b5d70b6823298f44e9137db00a60`）。結果表示補完後のv3も成功（exit0/13.443秒、SHA `38b6f141ef6b25eb00dd6c010e97c43830f919eeb01905c24542e59dfb34078b`）、設定を閉じて再表示した後も同じreceiptを確認。
- rootの画像確認でJSON整形改行が\u{a}になり、ASCII警告にも数えられることを発見。実行指定の比較はcompact JSON、登録全文はJSON文字列内のescapeを保ち整形改行だけ残した。最終 `extension-final-web-v1` は型/bundleと同じ実GUI成功、exit0/29.840秒、SHA `06f4c0815302a5829447a90a437ff75e252ba1d7dd033c8cde1f1f396097e587`。実際のRust/Node peer双方のverifiedログ、入切、denyへの初期focusと1秒待ち、approve後の変更比較/deny、inactive履歴削除、受領200の応答をhold→503にした後の同UUID読取1回/変更送信1回、設定再表示後の保存結果保持、pageerror0。画像 `/tmp/soda-extension-browser-G5iFug/extension-{settings,approval}.png` をrootが目視。fixture `.git/aidev-notification-fixtures/next-native-extension-gui/check-extensions.mjs`。

原典とSettings/ApprovalDialogのstyle bytesは一致（SHA各 `bcfdc5e677dcdcd943cb965a09d53617a8bcb879204c65149e1c0b96b596a3fc` / `58c60f04fb164d52b10a2d9a4e12617b39a3276daa21fa9558e4427c62dbe636`）。正式画素一致は未判定。現在のapprovalと別の保存済み旧approvedを一覧で示すapprovedAlive相当・その取消導線は次のmetadata補完へ残す（履歴からの条件付き削除は確認済み）。パッケージ探索/導入・有効化、面数/view定義、遠隔、正式T5独立点検/全体smoke/配布切替は未完了。今回の変更で形式上のT5完了や進捗の再加算はしない。


## T5継続：配布パッケージの接続（D75、検証中）

基準HEAD `36fdd0ee`。hostのtrusted WriteOperation factoryとpackage既存workerのCheckedSource/typed monitorを適用した。実際のCLI口だけを保ち、途中案だけのpath-checked公開APIは採らない。server/HTTP/journalと採用Vueの候補は準備中であり、接続済みとは数えない。

`package-store-v1`: `cargo test --release --locked -p sodashitsu-extension-package --features io --lib` 26件成功。実UID、私有HOME/state、TMPDIR=/tmp、umask077。exit0/18.130秒、ログSHA `277848cd9e2a3624362583e80e78a1228581a4c3c01f402ec2f1f631216beaec`。`.git/aidev-notification-fixtures/local-work-inspection-primary/package-store-v1.log`。既存CLI worker/配置・取消/期限/競合を含み、今回の内容差替え・同bytes別inode・異なるroot/Entryによるenable拒否とno-op・ticket完了前のmonitor公開を確認。Rustの新しい大規模server codegenはまだ開始していない。

### D75：接続後の限定確認完了（2026-12-06）

- `package-backend-metadata-v1`: hostのregistration対象8件とserverの`cargo check --release --locked -p sodashitsu-server --tests`成功。exit0/87.626秒、ログSHA `58cfe59447c176f4094c8fcccc71798806c13acf28c76d4fd1cb8048dc90fc68`。
- `package-runtime-v1`: `cargo build --release --locked -p sodashitsu-server --bin soda`と`cargo test --release --locked -p sodashitsu-server --lib runtime::extensions`成功。後者23件（包絡の重複排除・session分離・受付後照会・探索・権限再検査・IO/shutdown所有を含む）。exit0/713.270秒、ログSHA `67dfda4acadf58e6da67e7c4d641dbd552be5239fd992505fa1e84df56f87d8c`。binary SHA `5ed1a721d5fbcf5da81aae0a75c5f8e5116b6f40c8920ef8eaaa60629bbeb19d`。既存WIP込みの通常targetでありclean正式smokeではない。compile中のRust製品ソースは固定した。
- 最終`package-web-v2`: DTO/HTTP13件と採用controller4件、候補Vue型検査・bundle成功。exit0/91.565秒、ログSHA `c980c9c97a64a358dab24093a6194ae72ade4e32d6a813d78b7f62ca9bd069c6`。native manifestと一致するid/version/descriptionの厳密性も確認。v1も成功したが17件を再加算しない。
- 実GUI `package-browser-v1`はproject peerの起動前にログsnapshotを取得して停止（exit1/45.148秒、SHA `150b81dcf8ce2768dcd2d21cf79a66ec627fa9421a3fd7204dd469b80f19187f`）。実catalogはrunning、pageerror0。fixtureのみ、runningを待ち利用者のログ更新操作を行うよう訂正した。製品修正はしていない。
- 最終`package-browser-v2`: 実Rust server/Node peerでuser・projectの探索、cancel時変更送信0、無効導入、同じtarget/digestの明示有効化、projectだけ別途承認、双方のverifiedログ、操作IDとartifact/config結果を確認。exit0/29.730秒、SHA `c9b94a0cfe67b4a3cb01466c6be65ef1869c751e4dc233470b6d12d3fdb60dc5`、pageerror0。rootは`/tmp/soda-package-browser-SZkiji/package-{review,settings}.png`を目視した。fixtureは`.git/aidev-notification-fixtures/next-native-package-gui/check-packages.mjs`。配布物の差替えは実IO単体で確認しGUIでの重複試験はしない。package専用の応答喪失GUIは未実行（共有journal/controllerの対象試験とD74のcontrol実GUIを参照）。

各wrapperログは`.git/aidev-notification-fixtures/local-work-inspection-primary/`にある。D74で未了だった別digestの保存済み承認の警告と条件付き取消導線も接続した。表示面数/view定義、表示面・アプリ、ファイル/Git、正式T5独立点検とwork全体検証は継続する。限定確認をT5全体の完了・正式配布受入とは数えず、固定台帳の同範囲にも再加算しない。進捗率の対象範囲のずれは`docs/migration/progress.md`へ明記した。


## T5継続：通常表示面の接続（D76、検証中）

基準HEAD `b555460b`。原典の面配置・CSSとcurrent DisplayClient/FrameHost/DisplayOperationsを結び、架空rev/body metadataを持たない局所型へ切替。元の幅設定引継ぎを除去し、現subscriptionの実metadata準備だけを別に観測する。auth/machine失効時はUI操作観測を退役し、同session再接続は照会だけを継続する。Rust大規模compile中は製品Rustを固定した。

- `display-count-check-v1`: server `cargo check --release --locked -p sodashitsu-server --tests`成功。exit0/78.919秒、SHA `f828587cd936cd848e9c12a5360974ce91be08b35a8875ab634d7240e3cc885b`。
- `display-count-web-v1`: strict extension DTO11件と採用extension controller4件成功。exit0/4.238秒、SHA `4375bd8570088ffd8c5af1d2d2e3b1896405a49d7ac3b37ede540067afad99d0`。
- `display-count-runtime-v1`: 通常release/locked soda build成功、server libのexact run集計、catalog join、script policy撤回の対象3件成功。pane author/期限/閉鎖/停止/取得不能を含む。exit0/627.078秒、SHA `cee0f4f69f5abc8ea512771f6d00ddb14143ffb2bdf50fb2eb333edfd3a37ef5`。binary SHA `323623b80a2aa53d35123beea68bf17d607c9ed521da57f6be7ed7e0d373120f`。通常targetは既存11WIP込みでclean正式smokeではない。
- `display-web-v1`: DisplayClient18件・DisplayOperations14件・採用metadata/controller各1件（計34件）、候補Vue型/bundle成功。exit0/56.628秒、SHA `a996fa150f05b672554e321217f4ef09ffee85fa4087611c2965c0c7112c1ee1`。
- root静的点検後、旧frame退役で他frameのfocused印を消さない処理、実active iframe閉鎖時の端末復帰、static focus観測の退役、Endボタンのmousedown focus保持を補った。`display-web-v2`で型/bundle成功。exit0/118.874秒、SHA `0b6823f11181a3d8f147b255b424bba2dcc5bda30ffa557c3325dc0689467fc2`。
- 実GUI `display-browser-v1`: 候補Vueと実Rust server/PTY内sodactlでmarkdown本文、HTML formの実回答、同id別version更新と旧form除去、たたみ→トレイから復帰、帯、初期閉鎖float→開く、dismiss、ブラウザからのdisplay_ackを確認。exit0/35.016秒、SHA `492a1308e9be00503e0001ad563036dde2a589ea019900fe1a5091e363137811`、pageerror0。rootは`/tmp/soda-workspace-organization-display-browser-v1-dju4c6n1/tmp/soda-display-browser-Zhxkex/display-layout.png`を目視。本文iframeは現段階で原典とtheme/画素一致を満たしていない。
- 拡張した実GUI `display-browser-v2`は、通常面と物理切断後の復帰を通過後、script設定の取消初期focusがinactiveで失敗。exit1/25.025秒、SHA `44903fff98950487f83e0aed361e18f50bd2c20fc12200baa931c66a053d10d8`。raw failure:

```text
ExpectError: expect(locator).toBeFocused() failed
Locator: locator('.settings-dialog').getByRole('button', { name: '取り消し', exact: true })
Expected: focused
Received: inactive
```

原因はrefによるexpectedのproxy化で、nextTick後のidentity照合が不一致。shallowRefへ修正する。また設定を閉じた際にglobal policyまでunknownへ落として通常script controlsを消す処理、受領後のcanonical再読取をdialog寿命へ縛る処理もrootが静的に検出した。同じ接続の観測と確認/読取の退役を分けて修正中。script/mobile/final GUIは未成功であり成功に含めない。

採用DisplayFrame/Surface/PanePanel/PaneBands/Float/ScriptMark/SettingsDialogのstyle bytesは固定原典と一致。内部theme/scroll、main direct/prefix、埋め込みterminal/CDP、アプリとファイル/Git、正式T5独立点検/配布切替/統合・全画素・fresh最終reviewは未了。通常面の限定成功をT5全体や旧台帳へ再加算しない。


### D76：修正後の通常表示・script・mobileの限定確認完了

- `display-web-v3`は追加したcontroller単体のwindow fixture不足で2件失敗し、型/bundleは未実行（exit1/1.653秒、SHA `9f6bf2fb5eea299ba876826728d3dd1f58ca462ce8409184674251d16364eb95`）。既存summary settings試験と同じwindowの限定stubを用意した。rootは失敗収集前に誤ってGUI v3を起動し、旧bundleで同じ初期focus失敗となった（exit1/28.991秒、SHA `884efba02e7991549352b94c647aa735470a91076b891f11808503b8b0195bc5`）。修正後の退行とは数えない。以後は先行wrapperのexit0を条件にGUIを起動した。
- `display-web-v4`: 採用controller3件とmetadata1件、型/bundle成功。exit0/16.435秒、SHA `18646ddd4ad0a4bf237d5611005e0c710e2fb16d0bf9734b90850abf99ec977e`。既存32件と合わせ表示対象36固有単体、extension15件は別対象。dialog閉鎖で既知policyを保持、late read失効、受理後は同sessionでcanonical再読取、auth/machine失効で破棄を確認。
- `display-browser-v4`: 修正済bundleで実GUI成功。exit0/29.940秒、SHA `d6d296ead2ff68c03f2bad4c83627ffbeed6783b19059d89a603887aed869e43`、pageerror0。v1の通常面に加え、実物理socket切断後の再購読と本文復帰、script設定の取消初期focus→共有保存結果、dialog閉鎖後のscript操作ボタン、実script本文・trusted engage→実iframe焦点→作者へのaction、End→実端末焦点、設定禁止によるscript面閉鎖、390px sheet本文とdesktop復帰後floatを確認。画像`/tmp/soda-workspace-organization-display-browser-v4-zv492yuv/tmp/soda-display-browser-pm7xWw/display-{script,mobile}.png`をrootが目視。fixtureは`.git/aidev-notification-fixtures/next-native-display-gui/check-displays.mjs`。ACKをpaint完了とは扱わず実本文を観測した。D76のbinaryは上記count-runtimeのSHAを参照。

最終の軽微な整理としてframe keyのversionを必須にして空の代用を除き、承認説明の未実装な全画面通知の断言を現在値の読取へ訂正。型の再確認を行い、文言だけで全ブラウザ試験を再実行しない。T5全体の残範囲と正式検証の保留は上記どおり維持する。

`display-final-types-v1` は型再確認成功、exit0/11.787秒、ログSHA `c8edde07758e7e1a79b53976d931f0f8d602a0666bbecf69bdb74a64a993f039`。


## T5継続：アプリタブの作業端末・表示モード（D77、検証中）

基準HEAD `d3ae6a62`（D76をコミットしoriginへpush済み）。原典との差に合わせCreateへ実workerを追加し、表示モードとlastworker閉鎖を同じcurrent保存・認可へ接続した。別作成APIや互換処理を作らない。Vueへのアプリ接続・サーバーruntimeはこれから検証する。

- `app-domain-v1` はdomainのtask試験1件で旧pane配列位置の期待が失敗（exit101/31.165秒、SHA `db2b1b0bf3f6c8085fd536d65e8e02d3a5aace2f3b24cde359d6870db50f8c6f`）。新worker追加で先頭がAppとは限らなくなり、元の試験がApp anchor自体を選べていなかった。実App paneを内容で選び、元binding/focusと新規taskの実IDで検証するよう試験を訂正した。製品コードの修正はしていない。
- `app-domain-v2`: domain/appsの184単体・統合と8compile-fail doctest、計192件成功。exit0/5.378秒、SHA `6151b6f63ddaf366989ac2da748343e91096dbcc663e691bb60633a1b4fb1c46`。作成2pane・Appは無PTY・workfocus/zoom保持と保存再読込・optional/null/unique app検証・最後のworker閉鎖を含む。
- `app-web-contract-v1`: apps9件・protocol47件・既存AppOperations14件と候補Vue型成功。exit0/33.975秒、SHA `4232ffe29a6ee5e117254f8b32c5d3aa9b03ac11dac0c48c75dffa46c521bb57`。新しいset_perspectiveのowner結果分岐と既存画面接続はまだ後続であり、基礎codecだけで全体成功とはしない。
- no-op Updated:falseを拒否する既存decoderの修正について、`app-noop-negative-v1`でその分岐だけ旧実装へ戻し、同じ試験の実失敗を確認。wrapper exit0/0.860秒、Vitest exit1、SHA `cc9c42e4eeb7a65262e6fee90000a627f8038d0ba475847a024c66793c99148c`。bytes/mode復元済み、source SHA `f75757df0c53aa5f311f19380c77e7ac8f3cdc152ec2a330112b4cf913d500cd`。raw failure:

```text
FAIL tests/apps.test.ts > current app values and finite native JSON > keeps unsettled configuration IO unknown until a real result/error arrives
Error: invalid current protocol
❯ appConfigResult src/apps.ts:139:63
❯ tests/apps.test.ts:53:10
Test Files 1 failed (1)
Tests 1 failed | 8 skipped (9)
negative_test_exit 1
```

復元後`app-noop-positive-v1`は同じ1件成功（8件は選択外）、exit0/0.651秒、SHA `79284e62d7a7217b36d18af1974e3efc170564627d4c9968c041abf8cdc5baeb`。全9件の成功は上記contract-v1を参照し重複加算しない。server metadataは実行中、runtime/実作成・再起動・既存Vue操作・T5独立点検は未了。

`app-backend-check-v1`: `cargo check --release --locked -p sodashitsu-server --tests`成功、exit0/76.806秒、ログSHA `ae00d28ce624cfd4e44ee9c1d06ef8552ae50a6a870a5b409aa4a5fcabaa4340`。runtime実行結果は別途記録する。

- `app-runtime-v1`: server release binary buildとapps55・artifacts23・tasks28・tasks hub60、計166件成功。exit0/753.662秒、ログSHA `2ef6499d3b1f7000ac28bb05b6c22e1f9d2c8624a880741d0c5abfd010878f48`。このbinaryのSHAは `e9525ea54f418630bf0720a88bd2106ad0bdf1464b7d5e42bfd18482d4c10d45`。途中のpanesフィルタはmodule名にhubが欠け0件だったため成功件数へ含めない。
- `app-hub-v1`: 正しい `runtime::panes::hub::app_tests` で4件成功。exit0/0.502秒、ログSHA `a3947ebfa42be8ef65e0c5b4ea12ccb2af3e1cc2b83fefb9995cbe5a504ce3ae`。App自身はPTYなし、独立worker起動、現在IDでの通常復元/閉鎖、viewのreanchorを確認。server対象合計170固有件。既存Vueの実操作は後続。

`app-web-v1`: AppOperations16・app views5・候補projection5/management11/connection13/display controller3、計53件成功。ただし後続型検査は2件失敗（exit2/16.837秒、ログSHA `d427ddaba08209a43f9c5f160856f0d52e4ba23e19f1ee050a00764cdc88179e`）。ContextMenuの既存agentAction用ConnectionKeyを保持し、TabViewsのunion targetsをsomeで検査するよう訂正した。bundle/GUIはまだ未実行。

```text
ContextMenu.vue(304,10): error TS2304: Cannot find name 'connection'.
TabViews.vue(27,111): error TS2345: Argument of type '"tab" | "pane"' is not assignable to parameter of type '"tab"'.
```

- `app-web-v2`: root型修正後のcandidate型/bundle成功、exit0/16.628秒、SHA `260c7cf55b72ec8583c24d407ec3c38ae9710de6f8ddb07e5385adf97eea81e5`。
- `app-browser-v1`: 作成保存成功後、mainが通常パネルへ出てmain領域が空で失敗。exit1/25.076秒、SHA `f0c9898a04dc2ffb0fe4d8b020395631179eac55a4437322e33a533851dccc20`。rootが画像と実DOMを確認。検証済main ID集合を通常配置から除外するFIXを適用し、tab anchorは作業表示でも購読する。desktop/mobile両mainもexact joinする。
- `app-web-v3`: NativeApps owner4件とdisplay controller4件、型/bundle成功、exit0/16.887秒、SHA `3d0455e12e3ca3b98d90e95d3c3d95ac277f774dcb2235a460e59e0e2be103d8`。dialog閉鎖後の受付、同session再接続は既存ID読取のみ、auth resetとreadback中選択変更の退役を確認。前53件と重複3を除きWeb対象58固有件。
- `app-browser-v2`: main本文/実ボタン、worker PID/run/切替/可視resizeまで通過後、canvas描画をDOM文字で読んだfixtureが失敗。exit1/26.236秒、SHA `49f82293d9e34850b5af670c5e3da859e2f293d1e817f3284a2cea713220d7af`。既存candidate試験と同じbrowser受信terminal_rows＋paint後pane_ack、画像の観測へfixtureを修正した。製品の文字表示不良とは扱わない。
- `app-browser-v3`: worker実入出力・同DOM/run/PID保持、app前面で入力/resizeなしまで成功後、素早い再切替で古いcatalog revisionを送ってconflict拒否。exit1/21.720秒、SHA `cec768df66f5da3c853a7fe00ee541575b485e00215ce7d4fee53c2458574d3c`。terminal切替の実結果source_revision6に対し、次app切替はcatalog5を使用していた。無条件再送せず、受理済み操作のreceipt/readbackとcanonical catalogが揃うまで切替を待機させる修正を行う。

```text
ExpectError: expect(locator).toBeVisible() failed
Locator: locator('.plugin-view:visible').locator('iframe').contentFrame().getByText('SDK app count 2', { exact: true })
/api/v1/apps/operation: status=rejected, effect=none, error=conflict
```

NameDialog/TabViews/PluginView/TabWorkspace/PaneFrame/ContextMenu/MobileShellのstyle bytesは固定原典と一致（root比較）。画素一致は未判定。これらの途中失敗を成功やT5全体完了に含めない。

`app-web-v4`: NativeApps5件と型/bundle成功、exit0/17.639秒、SHA `c2a8e02f6e285cb4209fb1dbfa0d399daebf056c234687f48bcaaa1277a12c48`。source revisionを共有する他のpending構成操作も切替待機へ含めた。

`app-perspective-negative-v1`: 待機フラグを修正前相当のfalseへ戻すと、同じowner試験で実失敗。wrapper exit0/12.962秒、Vitest1、SHA `e5282756ee10c4a1767de6364da23fced5bb295f993c178a15a35fd88f3a5f9a`。source bytes/mode復元SHA `29a1fac77c98d81aabded576ceb2fea09ba01dc06350c0b6b208a1a05a44bf6e`。この失敗後にfixtureの未解放deferredでafterEachもtimeoutしたため、試験finallyで解放する訂正を加えた。狙ったraw assertionは次のとおり。

```text
FAIL native-apps.test.ts > holds perspective controls through write, readback and current catalogue refresh
AssertionError: expected false to be true // Object.is equality
❯ native-apps.test.ts:57:38
negative_test_exit 1
```

`app-browser-v4`: 切替待機・worker保持・非表示入力/resizeなし・物理再接続・追加view本文まで通過し、配置メニュー項目不足で失敗。exit1/55.533秒、SHA `8ea61a88725b823cfab60354f659746949dbac19ad55e26684809305099b0d20`。rootがstoreの許可配置が旧ExtensionStore.viewsを読んでおり、current AppCatalogと接続していない原因を確認。単一catalogの実binding/instance/run/現在宣言へ接続する。raw failure:

```text
locator.click: Timeout 30000ms exceeded.
waiting for getByRole('menuitem', { name: '左に置く', exact: true })
```

`app-standard-types-v1`: 通常tsconfigの確認はexit2/14.300秒、ログSHA `48b330b69aac8dac4bcb3ece5f69c6a78f3482bb35d40e4f6d2db2ac21d204ef`。通常設定にはadopted packageのaliasがなく、既存のsrc共有利用・候補型の解決に失敗。別件WIP WorkspaceOrganizationと既存ExtensionManagerの型エラー、ES2022の既存findLast試験も報告された。今回のcandidate型成功と区別し、通常配布設定の整備はT7で行う。無関係WIPを修正して成功に見せない。既存apps UI/integration試験はD77の実worker付き作成とApp単体閉鎖後worker維持へ期待を更新したが、通常配布での再実行は未了。

`app-web-v5`: owner5・配置読取1・store1とcandidate型/bundle成功、exit0/19.809秒、SHA `adf184d7f6cffa88eb8a0a6aa11dd4454ae12c5385e33f7d5e83e4bcf7ba293e`。復元後の同owner正例を含む。対象Webは既存重複を除き61固有単体。

`app-browser-v5`: tab追加viewが作業表示でも残りmainだけ消えること、戻したmain、配置メニュー表示を確認後、perspective受理中にmoveを続けて古いrevision9を送信し失敗。exit1/48.417秒、SHA `a59ca5c8de7e9b9e0339b1351f109fec6da0cd8636c0d255213a8053cb4cf131`。同じ構成revisionを進める操作はpending解決とcatalog再取得まで重ねず、既存ownerのsubmitをbusyで止め、配置選択肢も待機中は出さない。保護closeのcatalog取得はpending後の値を待つ。未決/失敗結果の確認口は維持し、正常終了の履歴は通常画面に余分な行を残さない。

```text
Expected: "left"
Received: "right"
/api/v1/apps/operation: move_view status=rejected, effect=none, error=conflict
```

`app-web-v6`: owner5件とcandidate型/bundle成功、exit0/14.622秒、SHA `4ec9c551de1d3bb1df119b906e3062a8bbd5614f4e88fd262bf6d11baa8bb7c5`。既存pending中の別構成操作をbusyで止める正例を含む。

`app-browser-v6`: pending中の追加viewボタンがまだ押せ、未送信busyになったところで失敗（views期待1、実0）。exit1/39.315秒、SHA `e5f55419c0dbe11b173a2f1b0954910417c2d2d60f8df8ae39f691dd3cc9ca47`。実mutationは送られておらず、成功には数えない。NameDialogのapp確定、TabViewsの追加にも既存pending/再読取と候補版を同じ待機条件として接続し、getterをVueのrevisionへ反応させた。

```text
Expected: 1
Received: 0
```

### D77：既存アプリ画面への限定接続確認完了

- `app-web-v7`: 最終のNameDialog/TabViews待機条件とreactive getterを含むcandidate型/bundle成功。exit0/21.310秒、SHA `7b3b6348033d6da48242e3cd4b373f19f947727dc35b59cd6dfa030c41781b1e`。対象61固有単体の根拠は先行v1/v3/v4/v5/v6を参照し重複加算しない。
- `app-browser-v7`: 実Node SDK authorと通常認証・実HTTP/WSで成功。exit0/48.521秒、SHA `b0e738b3a2b3959c5b29a2a7d071306de420dade3f79cca67a1da4e33b7aadcf`、pageerror0。NameDialogから実ラベルと一回の操作UUIDでApp＋worker作成、iframe内increment、作業表示と実PTY入出力/paint、同DOM/run/正のPID保持、app表示中の実iframe入力でworker送信0・viewport変更でresize0、物理socket再接続後のmain復帰、tab追加view本文と作業表示中の維持/main非表示、元メニューによる右→左移動・実binding更新、削除、実ConfirmDialogから保護closeの同UUID receiptと両pane回収を確認。fixtureは`.git/aidev-notification-fixtures/next-native-app-gui/check-apps.mjs`。binary SHAはapp-runtime-v1参照。
- rootが `/tmp/soda-workspace-organization-app-browser-v7-9cgf5_yy/tmp/soda-app-browser-GsrMmh/{worker-visible,app-with-view}.png` を目視し、端末の実sentinelとアプリ/追加viewの配置を確認。canvasの文字はbrowser受信terminal_rowsとpaint後pane_ack、画面画像を合わせて観測。raw author HTMLの内側themeは未接続であり、全画素一致は主張しない。

この区切りは候補VueとLinuxの限定確認。GUIサーバー再起動によるperspective復元、main script direct/prefix、terminal/CDP mount、appを含むworkspace全体閉鎖、標準file/Git、正式T5 taskcheck/通常配布切替/別worktree smoke/fresh最終reviewは未了。旧固定台帳へ加算せず、T5を未完のまま継続する。


## T5継続：mainの直操作とprefix（D79、検証中）

基準HEAD `de8086df`（D77/D78をoriginへpush済み）。`main-unit-v1`: current frame protocol21・prefix relay2・実ブラウザscript producer7の計30件成功。exit0/1.902秒、SHA `c5f7daa10a8905db4a7bc120aea6eb53344381c82312add417e408c9253df46c`。型・本物の固定childを埋め込んだserver・既存Vue上の直操作/焦点は後続であり、基礎だけで完了とはしない。

`main-types-v1`: PluginView import等の静的指摘修正を含むcandidate型成功、exit0/11.432秒、SHA `11ea1cbffe6c4ccd637edde6e0036e1155bf0afbc136393ce241322ec3f48515`。`main-script-v2`: captured getter/Reflect.applyのauthor prototype差替え代表を含む8件成功、exit0/1.902秒、SHA `87f9f1cade169c8ac355d6342da449977085a58aaf0958ea60d9c88de755beea`。前回と重複を除きmain対象31固有件。`main-bundle-v1`: candidateと固定display bridgeのbundle成功、exit0/2.227秒、SHA `00faa2326e1a8d63365f48b9fe5060c5dc7989444fbc83839c7826467a71ee58`。新しい固定childを埋め込んだ通常server binaryを一回ビルドしてから実GUIを行う。

`main-binary-v1`: 新固定childを埋め込んだrelease server bin成功、exit0/151.104秒、ログSHA `1e71a742f48153fc660e46d556e05dbc37044af6588a6225bc5941c7faa80a6d`。binary SHA `60d1042124eeca4370603c14cd29f9e32b96e3adaeb14d6be6bd1aee7a5b4c48`。RustロジックはD77から無変更なのでruntime一式を重複実行せず、当該固定frameと候補Vueの実接続を確認する。別件WIPを含む通常targetであり、正式なclean別worktree smokeとは区別する。

`main-browser-v1`: 実main本文が読み込まれたが、空で高さ0のkey-log p要素をvisibleとしたfixtureが失敗。exit1/34.229秒、SHA `ccb33e0600df505cac4cfde324aa09ee1f706b25623ab978d25a5798a88f2c88`。実際の入力欄の可視性をready条件に訂正し、文字/Escログの本文検証は維持する。製品は変更せず、同binary/bundleで次を確認する。

`main-browser-v2`: 初期main焦点・文字/Esc・実action・End→実pointer再入場を通過後、連続した禁止prefixの際に作者へcが1字漏れて失敗。exit1/16.647秒、SHA `77eeb9005b736fb27b5342eef67c661e648039fdd948fd491932412cb9673af6`。

```text
AssertionError: Expected values to be strictly deep-equal:
actual: [ 'a', 'Escape', 'a', 'b', 'c', 'c' ]
expected: [ 'a', 'Escape', 'a', 'b', 'c' ]
```

同binary/bundleへ読み取り専用のprefix/focus診断を足した`main-browser-diagnose-v1`は当該漏れが再現せず、許可app→app→terminal、旧port拒否とPTY送信なし、ordinary拡張面のengage/Escまで進み、同名pane scriptのengageで失敗。exit1/25.480秒、SHA `f1820ab8341a61ad0edae9bb1f2a48cb6914d9e9db7f90c68f0bbfd689d248b8`。prefix traceでは前keyの返答待ち中に次Ctrl+bがprefix-keyとして扱われる列を観測。30message/5action枠未満でありrate超過ではない。ID無しの古いfalse返答が新pendingを解除できる構造を読み取りで確認したため、有限単調request_idの一致返信だけを適用し、前key応答待ち中の次chordを分ける。原典にも同じ識別子無しの構造はあるが、TS版での実再現は未実施。通常pane scriptはiframe外枠のみをreadyとせず本文入力欄の実表示を待つfixtureへ訂正して再検査する。

`main-prefix-negative-v1`: 同じ遅延返信の実ブラウザproducer試験を修正前scriptへ戻すと失敗。wrapper exit0/1.860秒、Vitest1、SHA `c9e133d19f772bc7caaaa358ebcf2266c308c565cee1ef4cb536d647c7126f49`。bytes/mode復元SHA `05ff2158e85c2e4f558b13da26b963b18c82a8e2a3b7019ea274ba0850700bb2`。raw failure:

```text
FAIL tests/display-script.test.ts > script DOM/API producer > does not let a delayed old state reply clear the next trusted prefix cycle
AssertionError: expected [ 'prefix-start' ] to have a length of 2 but got 1
❯ tests/display-script.test.ts:60:52
negative_test_exit 1
```

復元後`main-web-v2`は33対象単体、candidate型、candidateと固定bridge bundle全て成功。exit0/16.050秒、SHA `66692541f97b4072fe17959d5760778e25cd65a5066901edb173f16922d39247`。新規要求IDは1..4294967295の単調値、old reply/blur/close/prefix設定変更後の返信は現在pendingを再開しない。純粋な二度押しは元のprefix-key消費を維持する。実キーの返答待ち中に次のprefixが来たケースだけ新cycleを開始する。原典を参照した処理の具体的な競合に対応し、旧RPCや旧frameへのfallbackは持たせない。実GUIで発見した固定childの修正を埋め込むため、server binをもう一度ビルドする。

`main-binary-v2`: prefix返信照合の新固定childを含むserver bin成功。exit0/154.742秒、SHA `e65b568c34b29a65b133eccd02df911cf5bbb77078d3060adbfa63b53b40fb0c`、binary SHA `f6437594ab0957f48b7aff1f6ee90f097908582f553a0a378513ee658fca944e`。

`main-browser-v3`: 連続prefixの作者への文字漏れは解消したが、prefix待機中に実catalog更新を挟むと許可tab移動ができず失敗。exit1/31.200秒、SHA `60a2195f73ebae91a87525fe63cfa6039ed7fac4c5e5352092509f9f23258c91`。実port traceで同じchord `{key:b,ctrl:true,...}` のprefix-updateが約2秒ごとに送られていた。親Vueがprefixオブジェクトの参照変更を設定変更と誤認し、child pendingを消していた。chordの値だけを比較するよう親watchを修正する。これは同じ実GUIの修正前失敗であり、childとserverを変更せず候補の親Vueだけ再bundleする。

```text
Locator: locator('.tab-bar [role="tab"][aria-selected="true"]')
Expected: "ece213b8-7d45-4937-918e-79f5b66acca4"
Received: "9bbcb8c8-41a1-4094-acda-8cc77e448e67"
parent prefix-update: {key:'b',ctrl:true,alt:false,shift:false,meta:false} (unchanged, repeated each catalogue update)
```

`main-parent-v3`: prefix chordの値比較へ変更した親Vueのcandidate型検査・bundle成功。exit0/13.553秒、ログSHA `f717d5f24610aa156ed6d673615f2048b8cab50f2e00d7b6fad1389a03f591ab`。固定child/binaryはmain-binary-v2と同一。

`main-browser-v4`はcatalog更新を挟むprefix移動、禁止キーが作者/PTYへ漏れないこと、app→app→terminal、ordinary拡張面のengage/Escを通過し、同名pane面へのengageで失敗。exit1/27.431秒、SHA `b287de19b1e76fff49d0d7d6d8bf05c0fc03398176105919b860013c640745db`。読み取り専用診断`main-focus-diagnose-v2`（exit1/28.384秒、SHA `269eca9de6d1ca2eac4bf297b3b26f27c05caa1077c4cf9bf2d04290021a04c5`）およびv3（exit1/26.924秒、SHA `8127341e5fa1723df771f56f6c99658a397d3d9fd54ae8b1ba0fb9980c26bf32`）で、pane iframeの実入力と正の交差・実ボタンのelementFromPointは確認できたが、クリックがdocument captureへ届かなかった。

原因を原典`display/engageGuard.ts`と`native-main.ts::installEngageGuard`へ照合。面/箱が変わった500ms以内のtrustedクリックをwindow captureで止める既存の保護で、原典E2E `support/displayScript.ts::settleEngage`も800msを待つ。新しいpane面を表示直後に押すfixtureが既存保護を考慮していなかった。製品guardは変更せず、実本文表示の確認後に原典の待機条件を使う。合否は待機だけでなく実engaged属性・Esc・PTY非送信の観測で判断する。

`main-browser-v5`: 修正済みの同一server binary/fixed child、main-parent-v3 bundleと原典のengage待機条件で実GUI成功。exit0/25.676秒、ログSHA `e5e08d0108069bb6bb2233eec5a49570c673a995d2b397975d0754d161aac2b1`。実入力/作者action、main Esc、End→実pointer再入場、禁止prefixの作者/PTY非送信、catalog更新中prefix、app間/terminal切替、旧portとmodal中拒否、ordinary拡張と同名pane面のengage/Esc、390px mobile mainを確認。pageerror0。`/tmp/soda-workspace-organization-main-browser-v5-eu2f7a_m/tmp/soda-main-direct-browser-P1xlae/main-mobile.png`をroot目視。T5全体の受入・独立点検ではなくmain接続の限定確認。

### T5 / D80 アプリを含むworkspace閉鎖（限定接続）

D79の限定接続checkpointは`82cb017a`でcommit/push済み。次にTerra mediumのworkspace-close案をrootが現在source・固定TS SessionService/SessionModel/ActionDispatcher/ConfirmDialogへ一次照合し適用。single/linkedともnormal grantと同じrevision、実slot、linkedのGit証拠を再確認し、既存apply_change_reportを再用する。Web用UUID要求へ一本化し、旧Web focus要求へfallbackしない。TUI/rename/addは現行の通常機能として維持する。

`close-web-v1`: `native-management.test.ts`12件、candidate型検査とbundle成功。exit0/14.724秒、ログSHA `773b0971de8be01f251feadff4acc33cfa3cff0fa107f90467ea87976a23c1e5`。背景app-only対象にはscreen/resize要求を出さず、single/linkedの一回送信、stale、linked unavailable時のsingle、実readbackと未知receiptを検査。Rust統合前に、旧テストの不要focus/layout計算を除去（app面をterminal digestへ渡す計算は新UUID要求には不要）。domain `close_workspaces→repair_focus`は対象workspaceがglobal focusならNone、残存workspaceならactive tab/paneへ修復し、Webのreceipt照合と一致することをroot確認。

`close-server-v1`: release/locked同UID・私有HOME/TMPDIR=/tmpでserver libの変更対象試験9件成功（workspace_management filter7件、Web HTTP2件）。exit0/341.787秒、ログSHA `7c353739b7bfa8bc0d6139cff1b8a07fe10a01d0c3c6f9f9091a135225dd6dba`。選択scopeのapp/view除去と残存scope保護、重複UUID拒否、汎用planner保護、既存private TUI/organization、正常cookie+live接続、実Git代表集合とstale single/linked確認拒否、受領後HTTP応答取消でも完了を確認。既存のunused/deprecated警告は変更しない。実Vue検証用のserver binは同じsourceを一度再buildし、旧binaryで新HTTPを検証しない。

`close-binary-v1`: 同sourceの実GUI用server bin成功。exit0/180.417秒、ログSHA `8624dcc53f05fc704821ce401a9b5d9e4c845e065ff20daa06465d87cdadc934`。binary SHA `431f1e8b85e69166afff42b3a077b5bce112e4d1e0aad3563388b2e2faf45240`。

`close-browser-v1`は取消後の確認dialogに対し「DOMから消える」と誤った期待で失敗。exit1/16.915秒、SHA `aa2a59b7c363ff5125c81c543208ddaf603475a9c35ab5f61e01fd232afaef55`。原典/採用ConfirmDialogは常設dialogのcloseで非表示にするため、rootが画像で取消後に通常端末へ戻ることと実templateを確認し、fixtureをnot.toBeVisibleへ修正。製品変更なし。取消時0mutation/同UUID/生存PID/背景選択維持の検査は残す。

`close-browser-v2`: 同binary/bundleで実Vueの単体/関連worktree閉鎖成功。exit0/15.894秒、ログSHA `28b552aa717f1783898f3cc4d987ae227b546fc5169f2ea4fc1cabf4e1764683`。通常cookieと実接続、実Node SDK app/worker、別workspaceを選んだまま背景行の既存確認を使い、取消0mutation/プロセス生存、再確認後一回適用、対象UUID消滅と全worker PID終了、残存選択維持を検査。実Git linked代表の既定offチェック、取消、再確認後の一括closeと同PID終了を確認。実ディレクトリとGit worktreeは残存、pageerror0。T5全体/正式smokeの完了とは区別する。

### T5 / D81 標準開発タブとファイル・Git（接続途中）

D80の限定接続は`76ea2af6`でcommit/push済み。Sol mediumの標準機能計画とeditor所有分析をrootが直読し、Terra mediumのbackend builtin/実Git graph候補を適用。frontendの既存Vue接続候補は私有WIPで未適用。rootはGitメソッドのshape・cancelとowner/原典描画を照合し、候補テストの誤った場所にあったworkspace照合（baseが別testの変数）をGitのcase内へ移した。octopusの件数検査の借用も適用時に訂正した。

`builtin-api-v1`: apps crate 36通常試験+6 doctest成功。exit0/6.735秒、ログSHA `ebab609c9ef4d468084240a54883cb568a15d4c51e2452ba24ed0dafdefd31b8`。3 strict variantはfake selectionなしでroundtripし、不正view/target/余分selectionを拒否する。

`builtin-backend-check-v1`: serverのrelease/locked --tests型検査成功。exit0/72.279秒、ログSHA `f0655628be055b2b79db537c246cfe3c16062118c011a840c5636ae8e94221af`。新builtin/Gitを同じ次回lib compileへまとめ、Rust sourceを固定する。

`git-web-v1`: 4から5 endpointへ増やしたremote試験に旧calledTimes(4)が残り1失敗。exit1/3.720秒、ログSHA `290c71eba7e6be5b5675429f7289565a84825781454c359d11f19b10aa94d166`。許可外・GET/query・capability失効の拒否は維持し、期待数を実fixture paths.lengthとfiles/read分へ更新。`git-web-v2`は関連10試験（残226件は対象外skip）とcandidate型検査成功。exit0/18.083秒、ログSHA `7c27a80be1a52bf8d9194843890f821e4002c303a9fb7720a6fcb435b93ba554`。原典のASCIIを保持するstrict codec、workspaceの照合、実HTTP path、history/graph両方のread取消と接続先制限を確認。

`builtin-git-server-v1`: release/lockedでapp control16、実Git HTTP7、octopus件数1、relay2の26対象試験成功。exit0/471.372秒、ログSHA `1053a6df900c9bd1bbc1c9cfea179ade0dd65fb7d80bc41e2d58c61d826b596e`。実journal/workerにより拡張停止中のbuiltin作成・配置・project解除・closeを確認。実mergeとsubfolder、cookie失効・不正body、既存Git diff/状態の同経路も確認。

原典の追加照合で、Git graphのrepo rootがpathspecを省くと空コミットまで表示され、原典`-- .`と異なることを発見。私有実repo `/tmp/soda-graph-path-proof-4sx8c02l`で同じbare Git実行を比較し、引数省略は空commitを含む2行、`.`ありは空commitなし1行を確認した。未受入の新graphの引数をrepo rootでも`.`必須に修正し、同じHTTP fixtureに空commitと原典比較を追加する。既存native structured historyは独立用途のため変更しない。原典のバイト文字化けや安全上のGit設定解除は再現せず、現UTF-8・制御文字排除・外部処理抑止を維持する。

`git-root-scope-v2`: root/subfolder両方で空commitを含む実fixtureを原典の一回のgraph出力へ比較し成功。exit0/450.292秒、ログSHA `0a8599fbb0005b887c74fe7d063038a4e8bc32cabf2a1aab00a93f700436a771`。影響した実Git HTTP一件のみを再実行し、既に成功したapp/relay全体は反復しない。

`tools-web-v1`: apps10/app操作16/file操作22、candidate app5/editor2成功（55件）。exit0/10.337秒、ログSHA `4ff14a93c3939f3dbf9f3f632698bb6b40a17e6a01647ad62378ba954917ec4b`。一方`tools-types-v1`は候補のTabViews workspace変数のTDZとtest内type query自己参照で失敗。exit2/109.068秒、SHA `824393dac1d99c5f084113bf5b5e3920cc77a0c2095486b3da1f4ff2fa6c32ae`。rootがローカル名と引数名を訂正した。

root一次点検で、plain client.stateのみを見るbuiltin computedの失効漏れ、PJが変わっても残るeditor document、save/checkの遅いUI更新、unknown/期限後の読取行き止まりを発見し、TerraのFIXを照合して適用。source publicationのreactive stampと同期document退役、同PJ照合、受領済receiptを残す表示ガード、明示追跡終了と新ticket読取を接続した。CallerGrant/files.statusの実コードから、同じ認証のWS再接続は異なる機器/認証への切替と区別し、write leaseを退役しつつ結果照会を残す。`tools-web-v2`はeditor4件とcandidate型/build成功。exit0/22.940秒、SHA `667916aece2d7a907d2a722d6defe34bdcde8c3d22138715dd9c1a871f1603c1`。

unmount後にknown savedとなる場合の下書きは、UI listenerだけでは消せないため、既存ownerにcaptured draft record/key/base/text/document IDを渡し、完全一致するknown savedだけ削除する。新しい下書き/unknownは保持し再送しない。`tools-draft-v3`のeditor5件は成功、型は狭めたundefinedからNonNullable型を作ってneverとなり失敗。exit2/27.837秒、SHA `52dd52909f47d67de53406b55f0bed14d4a92600db02ced0807fc300cfc29fc9`。rootが明示したWorkspaceEditorOwner型へ訂正し型/buildのみ再検査する。

### T5 / D82 配色・viewport（限定接続）

rootが原典と全private proposal/FIXを照合し適用。同じiframeを所有するnative shellへ元のpopover/CSS/復帰ボタンを接続。静的textはpre.soda-text、配色snapshotは作者コード前に適用、更新時もbodyを作り直さない。`appearance-web-v1`でprotocol22/display client18/script12とstatic5成功、staticの新規assertにVitestへPlaywright matcherを使う誤りと、旧sanitize試験がauthor root以外のtrusted theme stylesも数える誤りで2失敗。exit1/5.516秒、SHA `28198349a969c604b4f7b3578eed885527e56ff5590fbec0c28179ea0d9b7edf`。rootがmatcherとrootスコープを訂正。`appearance-web-v2`でstatic7件、candidate型/buildと固定child生成成功。exit0/21.625秒、SHA `6ac2bd14fe7489c47d5f88557483d8b11362c4219a325a801c3547ae876aae42`。合計59件の対象が成功し、未変更52件の再実行は避けた。実frame/CSP/popover/配色GUIは新binaryで確認する。

### D81/D82 実配信・ブラウザ接続の確認

`tools-types-v4`: editor owner の明示型と既知結果のnull絞込み修正後、candidate型検査/build成功。exit0/55.829秒、ログSHA `2d1810876b62e40af87a33091710de11680f133f7c0883de28dc53f41e49642d`。

`tools-appearance-binary-v1`: D81 builtin/Git root pathspecとD82固定childをまとめたrelease/locked server bin成功。exit0/220.424秒、ログSHA `24076343e63f5105e166963887e9fc54b00fe9e24b897607b48624c77d3eb9bb`、binary SHA `80e6beb3e665b62bad0a6d730f1ae6ee997ad27293ab6d3388f308e21a7031c6`。以降の限定GUIと実配信試験はこのbinaryを使用する。

`tools-browser-v1`: PJ設定後の実stateがnullで失敗。exit1/22.091秒、ログSHA `6c9f7f5c6345de1d3217ef37dc858da29eb20720edbd68a5d1ab3df65ca976e7`。root/実装Terraのsource照合で、採用ActionDispatcherの旧workspace.set_project_folderがcurrent接続に未結線と判明。既存dialogを現在のset_projectとoperation receiptへ接続する。T5受入は未完了のままとする。

`appearance-browser-v1`: theme更新・同一iframe・最大化・マウス/キーボード/子復帰を通過後、activation期限待ちのfixtureで失敗。exit1/32.883秒、ログSHA `9dff5bab4bd255918558997443a03ca83c7b3d6c5b4dc906df05e3275ec6e99b`。rootが実Playwright coreBundleのRuntime.callFunctionOn(userGesture:true)を直読し、page.evaluateのpoll自体が操作を再付与すると確認。私有fixtureをuserGesture:falseのCDPへ修正し、既存実portのcallback・実focus・activation無しを同一評価で確定して拒否応答をDOMで検査。製品の判定は変更しない。

`appearance-browser-v2`: exit0/31.162秒、ログSHA `bc4641c8961ca6d97c450da19ddd874be088bd777a82dbcd127cefbad4dd077a`。上記正例と操作無しの拒否、従来main/prefix/ordinary/modal/旧port/mobileの限定GUIを確認。pageerror0。実mobile画像をroot目視。`appearance-served-v1`: 実serverの固定publicページCSP/sandbox/hashとstatic text pre-wrapの2件成功、exit0/2.607秒、ログSHA `fc5078a6b5406ea9fcdf528cdb2825c2ac739ccceb705010023702c57298688b`。

static textの負対照`static-text-negative-v1`: text分岐だけを修正前root.textContentへ戻し、同じ対象試験が失敗することを確認。wrapper exit0/6.416秒（内側Vitestは期待どおりexit1）、ログSHA `1bda03bc483008963452a776edbdea387286c24b4e516d083e6e8d79a8b12f0d`。bytes/mode復元確認、復元source SHA `81d622fb0c1c533f378421b5740fd52a4736b0a7bcf69fb5dc91f5894fab9cf2`。既に同一修正済sourceのpositiveはappearance-web-v2で通過している。生出力:

```text
FAIL tests/display-static.test.ts > static DOM producer > renders text literally and Markdown through the sanitizer with current headings/tables/code
Error: Test timed out in 5000ms.
 tests/display-static.test.ts:46:3
Test Files 1 failed (1)
Tests 1 failed | 6 skipped (7)
RESTORED bytes/mode SHA256 81d622fb0c1c533f378421b5740fd52a4736b0a7bcf69fb5dc91f5894fab9cf2
```

全receipt/生ログは私有`.git/aidev-notification-fixtures/local-work-inspection-primary/<label>.{json,log}`。これらはT5の限定確認であり、T5全接続のtaskcheck・work最終review/smokeを代替しない。

### D81 既存開発タブの実操作と修正

PJ設定は current NativeApps のset_project・一つのoperation UUIDの照会/readbackへ接続した。`tools-project-v1`はcandidate用Vitest config指定漏れで対象0、v2は3件と型/build成功（17.608秒）、v3は同3件と型/build成功（14.070秒、SHA `ec5c5d1d34fe9a5580a1d09f5c31d945f8355b8aec0d9c2979fc4eb8ed1f843e`）。同じ物理接続とlocal選択を前後で照合し、受理不明の自動再送はしない。

v2〜v5の候補失効は、私有診断bundleで「選択時catalog無し・captured=null、後にrevision3」と確定した。`option.toBeEnabled`はselectへretargetされ、selectOptionはdisabled optionも選んだため、原典の利用者には選べない段階をfixtureが選んでいた。source revisionの保護は維持し、実optionのdisabled属性が消えてから選ぶ。PJ結果とcatalog ownerのsettle待機も保つ。診断の一時console sourceはbytes/mode復元し、v6以降は通常bundleへ再build済み。

v6はqueued結果を含む複数statusにfixtureのstrict selectorが失敗。保存はcurrent APIの非同期receiptであるため、既存「結果を確認」の実ボタンで元の結果だけを照会し、既知savedのDOMと実diskを確認する。v7の外部更新検査で、後から届いたfailed receiptの具体的理由を表示しない接続漏れを発見。save/checkの両方でfile_changedを表示し、入力と外部diskを保持するよう修正した。

v8はview pickerのdisabled option待機漏れ、v9〜v10は原典のshared draft/未選択ファイルを無視したfixture期待を修正。v11は本当の下書き消失を検出した。配置だけのremountでは FileOperations は維持されるが、UIの入力がowner.documentへ同期されず新しいVueがdisk内容で初期化されていた。UI入力とunmountを同一binding ownerへ同期し、read baseが一致する場合に限る。保存結果は別追跡し、base不一致のshared draftは保持して現在の書込ticketを破棄、明示再読込まで書けない。v12は移動後の入力・実disk保存まで通過し、別のpane context-menu selectorでfixtureが停止。実際の既存pane toolbar導線へ変更した。

`tools-browser-v13`: candidate型/buildと、私有HOME/通常cookie/実server/実Git/実diskを使う限定GUI成功。exit0/37.111秒、SHA `4b2de1257ef3335892d5e4ab7914f39344fef43034a4ce93aaa4cb524646ea72`。PJ設定、拡張0の標準開発tab、tree/name/Grep/行選択、composition中Ctrl+S非送信・composition終了後保存、外部更新競合と下書き保持、実merge graph SVG/完全OIDから差分、独立file view追加と右→float同UUIDで下書き・実保存、pane対象からtab専用builtinを除外、390px横overflowなしを確認。pageerror0。desktop/mobile画像をroot目視。正式T5全体受入・taskcheckは未完了。

v11は同じpositive fixtureの修正前生出力として保持する（新機能接続中の退行検出）:

```text
ExpectError: expect(locator).toHaveValue(expected) failed
Locator: locator('[data-workspace-view="file"]:visible').getByLabel('ファイル編集')
Expected: "floating saved
"
Timeout: 5000ms
Error: element(s) not found
```

限定GUIの途中実行receipt（全コマンド・生ログは同じ私有label参照）:

| label | exit | 秒 | log SHA256 |
|---|---:|---:|---|
| tools-project-v1 | 1 | 0.445 | `fdd5e0eb8d589a454f8862ea556f1c9c513ac8dca1865984b959d5fa2b36c897` |
| tools-project-v2 | 0 | 17.608 | `41c6bdffa8d35e5a1f8f608651ad5a0faff49832a6c9121bbd69978d0b7e9204` |
| tools-project-v3 | 0 | 14.07 | `ec5c5d1d34fe9a5580a1d09f5c31d945f8355b8aec0d9c2979fc4eb8ed1f843e` |
| tools-diag-build-v1 | 0 | 2.614 | `c0ad586a38a54df0e54ff6970501eb8c2c1e09f543e45c5def7b708fbd91e71a` |
| tools-browser-v2 | 1 | 34.833 | `d37efb5b54a0199f19c20810d4f22e8fd475f1ff8083e38736a5408b8ef41f2b` |
| tools-browser-v3 | 1 | 34.465 | `3a02e8ddbd12b37bd488fa72e41be6c144015ae8217c4cc1aa817296cda12f4d` |
| tools-browser-v4 | 1 | 36.118 | `fa01f13e3faade643d157f2068e0ff52a18d54e82e82b56a1cf2022d4a9d2b59` |
| tools-browser-v5 | 1 | 36.311 | `8e75ac5565e79d31e1ae2d8675eccde4b1175862cbf1b5a9cd3cbe48ea97a7b2` |
| tools-browser-v6 | 1 | 13.809 | `bc8430e0fc7481940e763239f7800a48a6410b7f0b12c37ff30017f6883e42ea` |
| tools-browser-v7 | 1 | 26.833 | `f6c00d415c455282d50151e4ede6155a0a3e874a79305d4bbfa54115cb26bf19` |
| tools-browser-v8 | 1 | 59.511 | `a332ceea9474266436ca7fdd279920663655e3b925cb5a5f9cb74391e0eab8dc` |
| tools-browser-v9 | 1 | 19.56 | `bad1e60b56b93a55e69f098187717888ac75e76689bfbfa15a13d60f9fcf631a` |
| tools-browser-v10 | 1 | 19.512 | `5a4edce91b111139405a89a4a564f6eb0777a3a7d9715348d906a245e5073c15` |
| tools-browser-v11 | 1 | 23.444 | `55370a9d5097b0c2ece07398b70ca617672275f20f71f399d6a75e2b646892aa` |
| tools-browser-v12 | 1 | 67.137 | `f62c8c23463ac9228d089057cf03fcb5d3c0cec4de2e547ce3aaa02d3d3ba556` |
| tools-browser-v13 | 0 | 37.111 | `4b2de1257ef3335892d5e4ab7914f39344fef43034a4ce93aaa4cb524646ea72` |

D81コードの限定接続checkpointは`126f12df`でコミット。D82固定iframeと本節の証跡を次のcheckpointへまとめる。T5全体受入は据置き。

### T5 / D83 埋め込み端末の接続開始

D81 `126f12df`、D82 `11a9d408`はどちらも作業branchへpush済み。rootが原典script mount/DisplayFrame/EmbeddedTerminal/SizeAuthorityと実E2E、現在のClient・NativeTerminalBridge・PTY owner・WSを一次照合し、Terra mediumのchild382行・server約1100行・parent約1000行とFIX/FIX2を全読して適用。独立T5点検前の接続途中であり受入済みとは扱わない。

`terminal-child-v1`: protocol23・script15の38件成功。exit0/2.047秒、ログSHA `c6bf796260102a38d83d03c5f8f5afd77d4205013aaf19200ee4805282cd74dc`。機能の明示、4slot/clip/原始DOM呼出しの保存・通知/破棄を検査。現在配信binaryのchildはまだD82なので、実GUIは固定child bundleとserverbinを更新した後に行う。

`terminal-grid-check-v1`: release/locked --testsでtestだけがtokio::fs feature不在で失敗。exit101/60.947秒、ログSHA `ee2173af4f05a0dd658713c2223caada0fde713b7eeff24e0954b23c80792364`。依存featureを増やさず私有小ファイルをstd::fsで読む試験へ訂正。v2成功、exit0/57.298秒、SHA `6e8e83a09b18a68d33e498f9476491db76931bf9acb943739249b007de7724da`。同sourceの実PTY対象test `terminal-grid-server-v1`を開始。

`terminal-parent-v1`: Client224・grid race2・resize7・focus3、計236件成功。続くcandidate型検査でresize mockの新result未指定とtemplateからlet focusLeaseのnever判定で失敗。全体exit2/32.523秒、SHA `39550a194d9aaec80db6b21e0aed3130b3f21a350212bf995c82f7daebe3113d`。resize mockはcurrent resized値へ訂正し、Escapeの原典一致はnamed handlerで接続する。

rootの静的照合で、初回同pane二つ同時mountのstatus初期化待ち、unknown acquireの同token cleanup、hidden時のreactive破棄、native Escapeの原典退出動作を追加修正対象にした。rendererのpaint guardが描画後必ず失効するというrootの途中懸念は、paintEmbeddedの実guardがprimaryのfinishedと独立だと確認して撤回し、不要な二重ownerを追加しない。

D83追加FIX1〜8をroot全読して適用。initial同pane同時mount待ち・unknown acquireの同token release・hidden時overlay退役・原典native Escape・入力例外の既存通知・副paintの実resetのみの再構成を接続。rootはadopted relayFocusが使うdata-native-component属性を補った。原典の型付きresize結果に合わせnative-theme mockも訂正。

`terminal-grid-server-v1`: 実PTYのgrid取得/更新/競合・deferred保持と復帰・切断・実31秒の期限切れ・無変化の世代通知・待機者限定配信・受理後reply破棄でもrelease継続、6件成功。release/locked/同UID/私有HOME、exit0/438.951秒、SHA `eb3ccec8fcee85667ea6358b38f4409f1d805ced8a3d417207664e9d10630233`。filterはmodule名grid_wsにも一致したため、後続のfallback対象1件は同じbinaryで0.25秒再実行済みで、独自件数には重複計上しない。

`terminal-parent-v2`: Web Client226・grid3・focus3の232件成功、続くcandidate3fileは21件成功/graph fixture1件失敗。exit1/13.674秒、SHA `61b1e48009e19de4e13f1d3b828ace644644ad5dc39223e0c5219870b7461ef3`。graphは専用gridへ変更したため旧resize-only mockにonPaneGridChangedが無く、current paneGrid結果へfixtureを訂正。v3はそのmock引数のcurrent predicateをmatcher期待から漏らしてfixtureのみ失敗、exit1/3.520秒、SHA `01ce22286a6905d9fa09f71cb4131615f908257dedc6d01fb3a8ba3145081c82`。

`terminal-parent-v4`: 同じgraphの一件とcandidate型/build成功。exit0/17.431秒、SHA `24dfe05a6bb3b75dbbcc888e0f49da468ff8008466ccd01109de8dc05ba8a591`。他21件・Web232件・変更のないresize7件を繰り返さない。fixedchild/serverbinの実配信更新とGUIは未実行。ordinaryへprimaryを持ち替える追加branchの待機も既存2.5秒へ収める点検修正を準備中。

D83 ordinary fallbackのFIX9は回帰試験だけを先に適用して修正前の実sourceで検証した。`terminal-fallback-negative-v1`は期待どおりexit1/2.809秒、SHA `07779817af6fed14512a4cd4bce36af48a45afd946805e4cd8f430fd4f50ed1b`。生出力:

```text
FAIL tests/client.test.ts > bounds ordinary fallback after an embedded primary is released during promotion
AssertionError: expected false to be true // Object.is equality
 tests/client.test.ts:1297:85
expect(guards.every(current=>!current())).toBe(true)
Tests 1 failed | 226 skipped (227)
```

その後product側の同FIXを適用し、同じ試験`terminal-fallback-positive-v1`成功、exit0/2.356秒、SHA `78a9145ad12d21ce915fe1a245bf1add89f6fc17f3cf7b0bce90700f4e965ffa`。後続型/buildにも含む。

D84はrootがSolのLINK-NOTESと原典script/codec/親/文書/実popup E2Eを直読し、Terra候補189行を全読して適用。mainのdirectRendered時はcurrentDirectも照合する最小条件を補った。`terminal-link-web-v1`: protocol24/script16/URL1、計41件とcandidate型/build・固定child bundle成功。exit0/23.636秒、SHA `8624f85cf2bdd1e94fb625104f6d5ccb9a76c81c3a5751b7104f06b2583842ba`。

`terminal-link-binary-v1`: 上記固定childと実grid serverのrelease/locked bin成功、exit0/215.786秒、SHA `ed92d1c2da9f8159f1bfe67464697ec49d474a4635c8ba04c1b1fccc3e37d560`。新binary SHA `4168f868b7ead3cdb00a22f288f780a765185c64be1a2ca2626b1faa2a5ea4ba`。以降このbinと現candidate bundleを使い、限定実GUI terminal-mount-browser-v1（再接続含む）とdisplay-links-browser-v1を別私有HOME/state/port/browserで開始した。原典の実helper/CLI/SDKとserved固定childを使い、結果は実DOM/WS/実disk・sttyで確認する。未完了のためT5チェックは据置き。

### D83/D84 実配信GUIの完了（T5独立点検前）

`terminal-mount-browser-v1`: 実native端末は描画されたが、長い私有cwdのshell promptが8行程度の枠でmarkerを押し流し、viewportの確認文字が無いとしてfixtureが失敗。exit1/52.463秒、SHA `c702d7218af23914ff7bc7c8024ff5e26dd28835480cf983ae748edf81c6de2a`。rootがDOMの実promptを確認し、私有PTY内のPS1を短くして初期画面をclearする前提へ訂正。製品コードは変更しない。

`display-links-browser-v1`: pane-authorの追加直後、まだDOMにないパネルtabのcountを読んで選択を飛ばしたfixtureで失敗。exit1/40.677秒、SHA `b110c28102be39755fb6831383ad958e43cb91e89c85a542f27d11c144aace6f`。原典PanePanelの既存role=tabの実表示を待って選ぶ。製品変更なし。

`terminal-mount-browser-v2`: exit0/37.746秒、SHA `14d30042e4df9af6b154b48a609cc654b5706c81be37ac887a8540de9bf119df`。同workspace別tabの実背景runを読み、実DOMのreadonly出力・CSS幅と実stty grid・ACK、入力の非送信、同paneの独立2面、異workspaceの固定拒否、interactive実screen click/textarea焦点・IME中Esc維持・実PTY入力とsource非漏洩を検査。実proxy socket切断から別connectionのwelcome、旧iframe退役と同runの再描画/ACK、readonlyの入力権復活なし、利用者再入場後の実入力を確認。plainEscによる退出、hidden/scroll clipでnative DOMを解放・再生成、390px mobileと日本語、dispose後の実baseline復帰まで成功。pageerror0。最終画像はroot目視、画像は部品撤去後を示すもので埋め込み描画中の画素比較の代替にはしない。

`display-links-browser-v2`: exit0/19.576秒、SHA `4564ed4db04d5d0fccc3ee499ce31bc544c64a0ef45fe100e8053d1b947f39d8`。実sodactlで出したpane-authorとSDK app mainの両方で実popupのURL、opener=null、Refererなしを確認。合成クリックとcredentials付きは0popup、入力値と同じiframe/sandboxを保持、pageerror0。最終app画面をroot目視。

共有NativeFrame/Focus変更のため既存main/prefix/appearance代表を同一bin/bundleで再確認。`appearance-browser-v3`は私有recipe作成の置換assertが不一致で生成できず、実試験前のFileNotFoundでexit1/0.229秒（生receipt参照）。rootが生成成功を確認してから実行するよう訂正。`appearance-browser-v4`は実tab選択を待つfixtureへ揃え、exit0/32.063秒、SHA `e48cc506523e62dc261af763802ec3f564b15049606d35bb8170c124f0ef76af`。既存theme/同一iframe/maximize/restore、main入力/Esc、prefix許可・禁止・旧port/modal、ordinary paneとmobileを確認。`terminal-frame-csp-v1`は新生成ページの実CSP/hash/sandboxの1件成功、exit0/2.705秒、SHA `d344ed1865d2a6e0f9d2d6e44c263e0fcdf4c7ee7de846076dbca6b4f7400d25`。

T5の質問/通知/拡張承認/パッケージ/表示面/app/ファイルGitと今回のscript操作の限定接続は揃った。これからT5全差分の独立taskcheckを実施する。work全体の正式smoke/全画素比較/独立最終reviewは後続で、T4/T6/T7は未完了。

### D85 T5点検指摘の保存待機回帰
- 修正前は既存のD83/D84候補bundle、修正後は`WorkspaceView.vue`のUI要求番号だけを変更した候補を型検査/build。通常serverはD83/D84と同じSHA4168f868b7ead3cdb00a22f288f780a765185c64be1a2ca2626b1faa2a5ea4ba、再コンパイルなし。
- private `next-native-workspace-busy/check-busy.mjs`を同一内容で実行。実HTTP saveのupstream応答を遅延し、実ファイル変更を確認してから同じmounted documentのhidden/visibleイベントで表示権限を退役させ、応答を返す。OSの実タブ切替の画素確認とは区別する。
- `workspace-busy-negative-v1` exit1/27.693秒、logSHA3e664614c63710044b526f365ac8d8b41c6c77602febc0a5c2f200790bcb87cd。狙った失敗の生出力:
```text
ExpectError: expect(locator).toBeEnabled() failed
Locator:  locator('[data-workspace-view="development"]').locator('[data-workspace-view="file"]').getByRole('button', { name: '再読込', exact: true })
Expected: enabled
Received: disabled
Timeout:  15000ms
34 × locator resolved to <button disabled data-v-38da1b30="" data-assistant-action=""> 再読込</button>
```
- `workspace-busy-positive-v1` exit0/41.322秒、logSHAc90fa26f941c2d4fcf70fc4593153032d55feaafe1a1505e773e1f6b7fe5dac8。candidate型/buildと同じGUI、実save1回/ファイル本文/再読込有効/pageerror0成功。テスト先行→意図した修正適用であり、製品sourceを一時巻戻す変異は行っていない。
- T5限定点検を完了。2round上限後のこの修正差分の独立再確認と全ACの検証証拠はfresh finalへ継承。T6機器/遠隔desktop、T7配布入口と全画像比較は未達として保持し、全体進捗率は据置き。

### D86 接続管理の限定実績
- `connections-web-v1` exit2/15.014秒、logSHAc2e69faaf823df52ad60a3636ae3b82749037656fe2df4b6b783b6f9e6d09407。既存MachineOperations6件は成功。candidateテストをdefault設定に渡したため新規3件は未実行として扱う。型検査のpending closure narrowエラーを専用settled関数へ直し、mutationの意味は変更しない。
- `connections-web-v2` exit0/15.176秒、logSHA3ddb62dcbfc8b72804a6b8309c42a3160d2fd369a2bc0e2e329d53f49540905e。candidate設定で新規owner3件、型/build成功。読取の重複抑制と失効後の遅い応答、結果不明の同operation照会/再送なし、login終了時の破棄を確認。
- `connections-browser-v1` exit0/4.662秒、logSHA8c734962c367a33936e2ad1d927daebaeec2fdc6ba3893050c8c9515a7ec764e。private `next-native-remote/connections/run-connections.py`と同check-connections.mjs。現行通常binary SHA4168f868b7ead3cdb00a22f288f780a765185c64be1a2ca2626b1faa2a5ea4ba、上記候補bundle。独立HOME/state/portの実A/B、system OpenSSH（私有-F configのみ付加）→実native bridgeで検証した。
- 既存その他→外部接続の実UIから絶対B stateパス登録→受理済み202→別画面と往復→元operation照会→実online/peer一致、無効化→有効化→削除の4つの実mutation各1回を確認。実root logout→既存LoginView→再ログイン後に旧receiptが残らず、pageerror0・SSH/bridge終了まで成功。tokenはログに含めない。
- 未達: remoteを選択した状態でのroot管理、失敗catalogの手動更新回復、全体の見た目比較、切替・同realm再接続/遠隔preview/desktop、T6全体taskcheck。限定checkpointでありT6チェック/進捗率を増加しない。

### D87 Client接続先の退役（UI切替結合前）
- `machine-transport-web-v1` exit1/6.121秒、logSHA631a7f65da0a168ada7fc0db650d5cbf5ca6af9d1e4008af0af88e9d907d1838。Client/scope対象242件中241成功。新remote fixtureのmicrotask待ちだけではreadyにならず、未設定finishを呼ぶセットアップ失敗と未処理unavailable1件。製品guardは変更せず、実ready観測を待つfixtureへ訂正。
- `machine-transport-web-v2` exit0/15.961秒、logSHA8e023e0e21ddbff339bdc07ce2ec9b6567ceae369ffbe3b2f7d0f4d0f45252e3。訂正した該当1件とcandidate型成功。他241件を重複実行せず、同じ製品差分に対する対象242件の成功を確認した。
- 新規試験は旧local読取と受理済み書込のlocal→remote→local失効、remote遅延読取と禁止APIのroot非転送、通常再接続の表示保持と明示退役の表示破棄、http成功直後のcaller継続/旧login/logoutの退役を確認。新APIはまだ画面から未接続であり、実機器切替の受入は未了。

### D88/D89 ownerと投影の限定検証（画面切替結合前）
- `machine-editor-realms-v1` exit2/15.265秒、logSHA5864f762f3e6b048d43bc890065e750a68e1cc0ebd127cd3579d8c1d041a56d6。editor既存+新規8、bucket2件は成功。型検査で古いcarryover試験fixtureのstore利用3箇所が残っていたため、fixtureもlocalの捕捉バケットへ変更した。旧APIを本体に残すaliasは加えない。
- `machine-editor-overview-v2` exit0/16.233秒、logSHAed1ba45f5c5769eb1e39614429cfe70d58330cced580c8794e67cf696ab5598d。overview4件と型/build成功。editorの成功10件は重複実行しない。実scope照合、監視失効後のfresh summary、root退役、原典full summaryのassistant除外を確認。
- `machine-projection-reset-v1` exit0/18.032秒、logSHA6fdbd68a18d3339293c41ad87a23a8cddd77f840b8d93dd0ea62a63aea8fb53d。nativeConnection16＋DisplayController6件、candidate型成功。旧graph paint/fit/connect/catalog/base viewと、機器切替でreceiptを保持/root終了だけ破棄・remoteでroot表示購読を再開しないことを確認。
- いずれもT6の内部接続差分。実A→B→local、物理接続更新、root logout中のhandoffと実下書き/保存の組合せは同じT6の残として保持し、限定単体だけで機器切替全体を完了扱いしない。

### D90 既存Vueの機器切替と実SSHの限定接続
- `machine-extension-reset-v1`: 拡張の切替pause/receipt保持、root終了時の破棄、remoteでの不明操作の再送禁止6件成功。exit0/1.799秒、logSHA74649ee33c4ee55bcfe422fbe5aa66e62973af2009092f705e574b5b3ddee319。
- `machine-integration-web-v1`: MachineSwitcher7、checked route8、phase1の計16件、candidate型/build成功。exit0/15.828秒、logSHA4dacc0c66c0d49986966810c3183a2a202825e5c221a293b097706dba679e22e。同一選択による旧準備の失効、handoff直列化とnextTick失敗、実scope照合/物理更新/再選択、root認証待ちと投影phaseを限定検証した。
- 実GUI用private `next-native-remote/gui/{check-machine-switch.mjs,machine_web_gui_fixture.py}`。binaryはD83/D84記録のSHA4168f868…、bundleは上記buildで製品変更なし。実A/Bとsystem OpenSSH→native bridge、隔離HOME/state/portのみを使用した。
- fixture調整の失敗も保存した。browser-v1/v2は起動前失敗（1.452/.547秒）、v3は既に稼働中のBを再startした409（.599秒）。v4/v5は復元後停止しているAと存在しないxterm DOM selector（45.940/42.333秒）、v6はAだけを起動して実描画/ACKまで到達したが通常端末にはないa11y treeを待った（42.271秒）。製品修正はなく、試験の起動条件とcanvas観測を訂正した。各runの生receipt/logはprivate local-work-inspection-primary/machine-switch-browser-vNにある。
- `machine-switch-browser-v7` exit0/28.034秒、logSHA2404f34cfd8390b21e60bcd5c9f36ef385853f839fcb0b9e7deebf38c24d0c3f。A→B→A→B→root logout/LoginView→A再loginを既存UIから操作。同じpane UUIDの実browser受信rowsと各段階のpaint後ACK、可視xterm canvas、入力wireの実宛先と反対側への非送信を確認した。通常canvasのためa11y DOMの文字を代替にしない。rootはrun-v7/remote.pngとpaint-8-A.pngを目視し、各INLINE_A/B_READY・LIVE_RECEIVED_A/Bの画面表示を確認。pageerror0。
- B選択中にもrootの接続管理画面を表示できた。B選択中の管理mutation、物理接続更新と実draft/保存の組合せ、preview/desktopは未検証として残す。T6全体taskcheckと正式workゲートは未実施、完了率は据置き。

### D90 物理接続更新と実下書きの追加確認
- private `next-native-remote/recovery-draft/check-recovery-draft.mjs`は同じ実A/B/SSH fixtureと上記bundle/binaryを再用。既存UIでfile view追加→実draft.txtを開いて未保存編集→確認付きB切替→fixtureが所有するSSHだけを切断→再接続→local復帰を操作する。
- `machine-recovery-draft-browser-v1` exit1/50.833秒、logSHAf42ed4a807dd18e5f43bf6d731ef942c93f2629b24e98cba40eeb8d65ae03507。物理更新と新接続上の実入力/ACKは成功したが、local復帰時にも表示される未保存確認へfixtureが応答せず、Playwright既定の取消でBに残った。rootは失敗画像と同scope/new connectionの実応答を確認。製品修正なし、復帰時の確認にも明示応答するようfixtureを訂正した。
- `machine-recovery-draft-browser-v2` exit0/27.724秒、logSHA7f07c1e4cd758e12791491860b34413e394723cea94e6290013be97800a37c13。scope/runtime/machine/profile/peerを維持した物理接続IDの更新、旧socketのclose、更新後の新pathの実rows/paint ACK/入力、旧pathへの入力なしを確認。初回と復旧のopen計2回を1.5秒の安定観測まで確認し、無期限の再試行抑止の証拠とは区別する。
- localへ戻った既存file viewの未保存本文とdirty印が復元され、保存HTTP0回、fixture cleanupでA/B実ファイル不変、pageerror0。rootはrun-v2/rebound-input-B.pngとlocal-draft-restored.pngを目視。遅延受理済みsaveとの同時切替や新peerのscope失効は今回のGUI範囲に含めない。

### D91 閲覧タブ設定の契約検証（画面結合前）
- `viewer-catalog-v1` exit0/22.872秒、logSHAb80975577cb2406d6e8207feb941755b6ec66d5976a842348cf7f505e4ffbbbd。Web共有設定4件とcandidate型は成功。Rustはjson feature指定を漏らしたため対象0件であり成功数には数えない。
- `viewer-catalog-v2` exit0/19.580秒、logSHA6b1f97c2b7b905cbda1a69cfd7d4f8b5fffdc12f42a44b80f544d82910b3ee5f。json feature付きrelease/lockedのprotocol共有設定4件と変更ファイルのformat検査成功。上限/重複/不足・余分なkey/UUID/制御文字/UTF-16境界/3種類と既存patch適用を確認。Webの成功を繰り返さない。server binaryはまだ更新しておらず、このfieldの実HTTP保存と画面操作は後続で検証する。

### D92 閲覧タブのroot設定owner（実画面結合の途中）
- `viewer-owner-web-v1` exit1/3.014秒、logSHAb88ff5311316e7c6673c95a688c67051a63847aa9350bd621b08aa7325afe592。13件中12成功、直列化の新規fixtureだけが失敗。2番目のmock応答も即完了したため3番目の正当な保存まで進み、途中のcall数2という期待が誤りだった。2番目も明示完了するdeferredへ変更し、実際の同時送信の非発生と次revisionを確認する。
- `viewer-owner-web-v2` exit0/12.851秒、logSHA87c9d0357ac1a5fe14af53060c10989c2da3e4e37a4e9c0ac22f6ff81ef5eef6。訂正した該当1件とcandidate型成功。他12件を繰り返さず、同一製品差分で13件の成功を確認。保存済み5field比較・CAS競合/不明の非再送・root終了後の遅い結果・元のtrim/確定選択・scopeのABA/監視失効/下書きと独立した一覧保持を検査した。
- `viewer-catalog-binary-v1` exit0/180.219秒、logSHAaecfcb8a21c9d46b9b65742026d6ea599c4565cd2e2ba0dd7d550d81cc4c68f8。release/locked通常server build成功。新binary SHA `fc64ac836cc39699989e1786409a55357246093208f0c7592a28270bd1a3adb8`。D91のfieldを含み、以後の実previewとcatalog検証はこのbinを使用する。候補Web bundleはまだD90であり、実HTTP/UIの確認を済ませたとはしない。

### D93 既存Webプレビューと現ownerの接続（実GUI検証中）
- rootが原典WebPreview/閲覧store/server methodsとnative PreviewViewer/Client/machine scopeを一次照合し、Terraの共有owner/採用画面/専用port差分を全読して適用。CLI offerのcleanup区分、原典フォームの既定値と入力保持、個別paneとroot全体の退役、更新中の選択、接続待ちの元レイアウトを適用前の点検で揃えた。mainのroot helper結線と退役通知もrootで行った。
- `preview-integration-web-v1` exit0/20.616秒、logSHA55115b0d8e6151960a85d006f22e2abf607bb22038119c4fbf558b7c29461920。port7＋route9、candidate型/build成功。購読が無い実pane status、古いstatus reply、実scope/physical捕捉、別paneを保持した個別退役とforceの全退役を確認。
- `preview-integration-web-v2` exit0/17.567秒、logSHA7d295df79969626cdbaefda284ff088f0b9b040531fbd02be518d4fa2141aa89。不要旧helper RPC除去と未接続desktop/vscodeの作成拒否の追加1件、型/build成功。原典バーの左右移動失敗はtoastへ渡し、root不通時は変更を無効とした。保存済み他種類の行は消去しない。
- `preview-client-web-v1` exit0/17.459秒、logSHA7539662eb3b8c069fd26ff98666ae09d7d0b39ad9e1a3116fcb7b1e88015ce30。既存previewの3describe、追加3件を含む23件と型/build成功。実MachineTransportのscoped HTTP URL/header、root非転送、statusのrun/pane厳密検証、遅延応答のview/realm失効、明示replaceだけの送信を確認。wrong paneは既存status APIと同じProtocolErrorへ統一した。全面Client試験を繰り返さない。
- 実GUIはprivate `preview-gui/check-preview.mjs`、D92のbinaryと上記最終候補bundle。browserは実server URLを使い、静的候補ファイルだけを差し替える。実API/WS/preview gatewayは変換せず、Origin/Hostを維持する。通常配布のCSP/static入口の正式受入はT7に残す。

### D93/D94 実helper・閲覧タブ・最大化の確認
- GUIの起動条件失敗を記録する。`preview-browser-v1` exit1/16.702秒、logSHA50fb64be3e460631772027bf69b269421aed973de2ab992412307e5cc873e731はprivate fixtureが未導入wsをrequireした起動失敗。追加依存を入れず、既存Playwrightに同梱されるwsServerを使うよう訂正。fixtureの残存processがないことを確認した。
- `preview-browser-v2` exit1/25.376秒、logSHAcb67496c6b34f8313a7f75381af8b957c79694c9f627d5c21f410a8f23b17f16、v3 exit1/32.150秒、logSHA578a5e070a7ae8f8680cb587c3cb82ebaf2562a3665ed96d038fa9534cd1359e。合成static応答のaddress-space分類により、実management WSがnet::ERR_BLOCKED_BY_LOCAL_NETWORK_ACCESS_CHECKSになった。診断で特定し、通常案内しているサイト単位のlocal-network-access権限を試験browserで明示許可した。製品認証・許可判定と起動flagは緩めない。
- `preview-browser-v4` exit1/53.820秒、logSHAe7919a457f29a2614525340583c72d5471df9bf317d2772691aabdb835651ca8。local実helper、実アプリのfetch/HMR、文書markerのwork tab/rename/reorder保持まで成功。remote workspaceのfocus切替完了より早く追加したfixtureで別workspaceのタブを作り、意図した画面の可視待ちが失敗。実paneの可視化を待つ条件へ訂正。同時に最大化の実console例外を発見し、D94回帰として分離した。
- `preview-maximize-negative-v1` exit1/26.068秒、logSHA8d5d0bf102c13611d9c1a86fa5f3eabdc2439c54ec3e9d9823a43bfd4df40f3c。修正前の通常candidate bundleで実ボタンを押し、実surfaceの:popover-openで意図した失敗。生出力:
```text
Error: Error: expect(received).toBe(expected) // Object.is equality
Expected: true
Received: false
Call Log:
- Timeout 5000ms exceeded while waiting on the predicate
```
- その後2ファイルだけにD94を適用。`preview-maximize-build-v1` exit0/13.102秒、logSHAa6a849b513c095d08627008ecd7a2857e46b9bf8067903513a52686856abea7e、candidate型/build成功。負対照のための製品source巻戻しはせず、試験先行→修正を適用した。
- **同一fixture** `preview-maximize-positive-v1` exit0/29.029秒、logSHA0e7165cbca48f5e660b54da498d322caf68c2f1520b83aaa459174ca9dbae262。localと実OpenSSH先のhelperから実HTTP fetch/WS HMRを描画。2browserのcatalog共有と独立選択、原典改名dialog・左右移動と同期、work tab/最大化/並べ替え後の同じiframe文書marker、remote行の共有削除を確認。pageerror0。rootはlocal-retained.png/remote-app.pngを目視し、実アプリのfetch-ok/hmr-okを確認した。
- sanitized events.jsonでhelper bind/startがroot WS、remote acceptが対応したchecked scope/physical WSの同viewerであることを確認。初回実機許可prompt自体、root再起動後catalog読戻し、CLI offerのhidden/失効/cleanupとpreview物理更新、workspace/画面/mobile横断、正式T6taskcheck/配布CSP/全画素比較は今回のGUIでは未完了のまま残す。

### D93 CLI要求の非表示待機・物理更新の追加確認（継続中）
- private `preview-lifecycle/check-lifecycle.mjs`は通常shellの実Bペイン内で実sodactlを起動する。CLI register/open/viewersは通常pane認証を使用し、画面の成否をfixture自身のWS受信だけで代替しない。binaryはD92、Web bundleはD94の正例と同一。sodactl SHA `6b65b409f81123416fc9e7b352a1f3c8e26608c642bf29134a35cdf730a5a1ea`。
- `preview-lifecycle-browser-v1` exit1/28.380秒、logSHAca4f4d98c650f985b7334a59b775b8f735dec41a2d0730077dee94cde3a40044。実CLI openとアプリ表示は成功したが、別画面の下にあるpreviewへのCSS可視判定が誤りだった。rootは画像とAppの既存重層構成を照合。前面ConnectionsScreenと背面baseのinertを確認するfixtureへ訂正し、hidden中の非accept/CLI未完了確認は維持した。製品のレイアウト変更はしていない。
- `preview-lifecycle-browser-v2` exit1/60.690秒、logSHA3f6f3fcc54c85d2e1402abde12874a433fa615b2751c17f9c48750c4a61892d9。実CLI要求のreadyをbrowserで確認し、別画面・別workspace中は未完了/acceptなし、戻った後だけview_openedと実アプリ表示になることを確認。同じiframe文書markerも保持。続く実SSH切断では旧iframeが撤去されたが、再接続で閲覧タブの選択が解除され端末表示に変わり、helper可視確認に失敗した。rootは失敗画像・wire・原典StoreAdapter/restoreView/setViewと閲覧選択callbackを照合。元Vueにもある復元時のwork選択通知が原因とみられるため、通常タブクリックの通知を保って修正する。後続のfresh CLI open/削除後unwatch/viewers空はこのrunでは未確認。

### D95 再接続時の閲覧選択保持の回帰確認
- `viewer-reconnect-negative-v1` exit1/2.454秒、logSHA0147860d91bd98029f7afb37aaa270f842a18a70b38474fab13f11e9f2ceb36d。試験だけを追加し、修正前sourceの実StoreAdapterとviewer storeで意図した失敗。生出力:
```text
FAIL native-viewer-reconnect.test.ts > keeps a viewer selected through snapshot reconnect but a work-tab selection still clears it
AssertionError: expected undefined to be '20000000-0000-4000-8000-000000000004' // Object.is equality
- Expected: "20000000-0000-4000-8000-000000000004"
+ Received: undefined
native-viewer-reconnect.test.ts:23:74
```
- `viewer-reconnect-positive-v1` exit0/17.831秒、logSHA19b206ce4b3bfcac97eab4eed6d0ac2a95a7043763fa5395e42bfa8975d8d758。復元時の通知抑制だけを適用した後、同回帰1件＋既存viewer store6件、candidate型/build成功。通常setViewで解除・root終了で解除も確認。現在bundleはindex-CAfYoRY1.js、server binaryはD92から変更なし。
- **同一GUI fixture** `preview-lifecycle-browser-v3` exit0/40.215秒、logSHAae5b99504a47bb04100acbeb9f927c5487a592c261420dee2d420cb243ee94c5。実CLIの初回open、別画面/別workspaceのready待機と復帰accept、同iframe文書保持、実SSH物理更新後の旧frame退役・閲覧選択保持・新helper/新CLI open、削除後の実unwatchとCLI viewers空を確認。wireには旧/新physicalの2pathとroot helper pathがあり、4acceptは意図した4openに対応。pageerror0。rootはscreen-hidden.pngの前面ConnectionsScreenを目視した。非表示時のready観測後の非acceptは当該有限区間の証拠であり、無期限待機や失効全ケースの受入にはしない。
- 追加の環境読取のみ: 現WSL sessionではGio/Gstは存在するがGstVideo namespaceとPortal RemoteDesktop interfaceは存在しない。captureやOS入力許可の取得・依存インストールは行っていない。デスクトップsourceの実機成功とはせず、原典helper接続の対象試験と実機条件はT6残対応に維持する。

### D96 Copilot入力元と既存要約の接続（途中）
- rootがWeb差分4ファイルを全読して適用。source decoderは既存reportIdentityへ接続し、runner/設定/専用IDの検証を広げない。採用ConversationWindowのCopilotだけの要求抑制を解除する。
- `copilot-summary-web-v1` exit0/14.969秒、logSHA2aa3bd5268e6a7e7fd7fb9bcfa802a6af18abe9ef9f336ecb6a2b63c696ee8b1。入力元2件＋既存summary Clientの追加1件を含む15件、candidate型成功。strict UUID/応答元一致、既存runner以外の拒否、watch/cache/generateと遅い結果の破棄を確認。221件の非対象は実行していない。backendと新candidate bundleの結合はまだ確認していない。
- actual GUI案は既存summary fixtureと実Copilot hook/recordを再用。今回変更しない設定の二browser/reload全面確認は繰り返さず、初回の実設定とCopilot生成/更新/再構築/cache/同run会話切替へ絞る。rootが全174行を読み、不要な再検証を除去し、表示画像を追加、syntax検査成功。backendの対象試験・通常build後に実行する。
- Rustのprivate案10ファイルをrootが全読し、入力元cacheとrunner専用IDの区別、既存保存名/形式、同FD header/cursor確認とpublication経路を一次照合して適用。`copilot-summary-source-v1` exit0/24.146秒、logSHA976dfba2c45eea907094a2a0fe7bc21efcac926e16aada8f416e0b87a87f2b10。Source9件成功。Copilotの追記/未完EOF/不一致・未完headerとcursor拒否、既存Coreの予算/同名差替え/ディレクトリ差替えを確認。
- `copilot-summary-bundle-v1` exit0/3.722秒、logSHAabec367209eb89acab1998b6fa98539bed2eb8c4a539c712bc672c8c7e45e6fe。候補bundle成功（index-0JmgycLc.js）。
- 高コストなtest/binary buildより先に`copilot-summary-check-v1`を実行し、exit101/122.891秒、logSHAcd4dbba0c36fca709eb5b4cae45c3430ae25cdd792d6ce44e309aa83a5c2e9ae。notice workerのrunnerとsource比較が一か所未変換、テストでsha2 0.11のdigestへ未対応LowerHexを使用していた2点を検出。前者も同じ明示matches_runnerへ変更し、後者は独立に算出した固定SHA期待値へ訂正。製品の失敗を実行成功として数えず、後続の対象server試験で確認する。
- watch初回応答にも現在のCopilot入力元を返す小差分と、既存実WS試験内の応答確認を追加。Webは上記の既存strict source decoderを使い、runner/model対応は広げない。現在は修正をまとめた通常serverの対象試験とbinary buildを実行中、sourceを固定している。
- `copilot-summary-server-v1` exit0/1176.936秒、logSHAf3f74851eadd888e77413cdcf312c88f72ad2954df2c95ecddb523b7cc95f5bf。release/lockedのrecord7件・sessions3件・summary_cache18件・既存実Copilot WS1件、計29件成功。cache/runner ID分離、既存Core保存、Copilot生成/差分/再構築、保存前header不一致と同run会話変更後の拒否、初回source watch応答を確認。対象外のテストは実行していない。
- 同recipeで通常soda build成功。初回のtestバイナリ最適化は14分27秒、通常binary buildは4分57秒。検査中にRust sourceを変更せず、Source/Webの成功済み試験も再実行していない。新binary SHA `9e178ae3d273f98bee96e97bf38df8693ea774d020e92ba7fbbfbfcfbe9e55d3`。候補bundleは上記index-0JmgycLc.jsを使い、実GUIをこの組合せで開始した。
- `copilot-summary-browser-v1` exit1/37.235秒、logSHA9ca5ae9f195b0bf803fe6d6ebc84a97f7eab15f172d1fcb917324c4d8f0dd0eb。実Copilot hook/前面プロセス/端末は起動したが、PaneFrameとContextMenuに残ったCopilotだけのsummary除外により画面入口が無く、操作待ちで失敗した。rootは画像と原典/採用sourceを照合し、その2つの除外だけを外した。生出力は `Expected: true / Received: false / Timeout 15000ms exceeded while waiting on the predicate`。fixtureを緩めた成功にはしない。
- `copilot-summary-entry-build-v1` exit0/18.245秒、logSHA8921b021c549e43ca7d1eb4e539aad306c450a22647d1a2b9c95a81d486f1f10。上記2行の変更後、candidate型/build成功。新bundle index-COglxb7s.js、Rust binaryは変更なし。既存のagent/record条件と原典template/styleを保ち、右クリック導線の実GUIは今回静的照合までと区別する。
- **同一fixture** `copilot-summary-browser-v2` exit0/38.011秒、logSHA6f3f15cc5bc38e5e712ac0f770471aed1bb624b12a756a6976fc3977e16f519e。実ペインのCopilot reportとsession-stateを入力元に、既存Claudeの制御用実子プロセスへ生成/更新/再構築を各1回、同sourceのcache再表示で追加生成0回を確認。別cwd/専用session/選択model、追記だけの増分と前要約、再構築の全本文を実prompt/argvで確認。4回目を保留して同pane/runの実hookから会話を変更し、旧結果の非表示/自動再送なし、5回目には新本文だけを渡すことを確認した。pageerror0。
- rootはsummary-generated.pngの要約結果3とsummary-fresh.pngの結果5を目視。これは既存実行fixtureを使ったOSプロセス/API/UIの結合確認であり、外部商用モデルの品質・認証やCopilot自動/通知要約・遠隔対応の実証ではない。正式T4全体点検と配布受入・全体進捗率は据置き。

## D97 Linux desktop候補の接続・先行検査（進行中）

対象HEAD `93659744`＋D97所有差分。既存VueのRemoteDesktopWindow/DesktopSettingsとcurrent Rustの専用WS/mux、default-off policy、既存固定Portal helperを接続。型検査までは適用済み、実OS受入とT6全体taskcheckは未了。

- `desktop-domain-v1`: exit 0、30.653秒、log SHA-256 `ce8565fdd6b1d8fd01e3d9f278b9a998a4bacf9280d3bc78b898d9011f9ab20c`。実行recipeはprivate `desktop-domain-v1.json`、生ログは既存local-work-inspection-primaryの同名log。
- `desktop-web-v1`: exit 1、3.936秒、log SHA-256 `97318a6264aa65663df5c11c257b60f21eba4cf6c37746edcce4d46c56564288`。実行recipeはprivate `desktop-web-v1.json`、生ログは既存local-work-inspection-primaryの同名log。
- `desktop-web-v2`: exit 0、22.327秒、log SHA-256 `e227ab44898cd5f665ec8b0497da73efaf9d4c0725cb589d6c619c3bb198ce59`。実行recipeはprivate `desktop-web-v2.json`、生ログは既存local-work-inspection-primaryの同名log。
- `desktop-check-v1`: exit 101、94.067秒、log SHA-256 `d1e56fefffd6e799cc7c6e15c9bccf9ccd71bd73ed9965bf527c482e276378c2`。実行recipeはprivate `desktop-check-v1.json`、生ログは既存local-work-inspection-primaryの同名log。
- `desktop-check-v2`: exit 0、91.277秒、log SHA-256 `347ec9d5029eeae9acf229c838594aeff788f816337f79242be25573ab912aff`。実行recipeはprivate `desktop-check-v2.json`、生ログは既存local-work-inspection-primaryの同名log。
- `desktop-bundle-v1`: exit 0、6.638秒、log SHA-256 `521f4b53615be6954a46d4017a340bd34969f432f65320958c4d68daade3c850`。実行recipeはprivate `desktop-bundle-v1.json`、生ログは既存local-work-inspection-primaryの同名log。

結果の範囲: domainはprotocol strict_controls 1件成功。machinesのcontrol filterは0件であり試験成功数には加えない。Web初回はNode test環境にlocationがなく2件失敗し、testだけにscoped stubを追加。再実行はcandidate19件＋Client設定2件と候補vue-tsc成功（その他236件はfilter対象外）。server初回checkは内部observe3メソッドのmodule公開範囲とtestのstd/async Write衝突を検出。修正後release/locked --tests check成功。候補Vite bundle成功。新dependencyはimagesize0.15.0のみ、Cargo.lockの他の更新なし。

静的点検: 別Terra contextの限定preapply境界点検で検出した外部policy CAS不一致の安全なreadbackを修正。root検出の受領済みHTTP取消後settle所有、pending control解除、終了時の同期失効、frame再解析とstdoutの10ms/8KiB制限を修正。throughput v1は通常入力によるstdout starvationを別contextが指摘、v2でflush後・command前のread機会を固定し差分再点検済み。これは正式なT6全体taskcheckや最終reviewの代替ではない。

`desktop-server-v1`は対象lib desktopテストと通常soda buildを実行中。候補GUI/APIは実A/BSSHでdefault-off・既存設定画面・CAS・共有拒否後PTYを確認する準備中。成功・実行時間は完了後に記録する。Portal/GstVideoが利用できない現環境では、実OS許可・画素・入力・配信中sourceの終了を未検証とする。合成画素や依存不足の失敗経路でこれらを受入済みにしない。

### D97 helper control ACKの限定確認

固定原典の実InputGuard fixtureを再利用し、変更した同梱PortalHelperのcommand/commitを直接検査（GI/OS APIは呼ばない）。通常enable/offのseqと実状態、保持キーrelease、permission/device不許可時false、後続revisionによる古いACKのpublication抑止の3件が成功した。

- `desktop-helper-positive-v1`: exit 0、1.322秒、log SHA-256 `4170160454585d6e2193fd25bf1d3a6017cf686d14c55b77c6f8e5a51a178439`。
- `desktop-helper-negative-v1`: exit 1、1.317秒、log SHA-256 `e402c55f43ed3bf95c4f0755b3ffaea3c8d5c7424216ba7212739664ad8c5aba`。

変更前の固定原典helperを同じfixtureへ指定した負対照は、ACKが存在せず次の生出力で失敗した（3test・subTest込み4error）。ファイルを書き換えず、明示した実helper pathだけを切り替えたため、稼働sourceの復元やRustの再ビルドは不要。これは新helper ACK機能の検出確認であり、OS入力の成功ではない。

```text
  File "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/next-native-remote/desktop/portal-control-fixture/check_control_ack.py", line 39, in command
    line, revision, _seq, done, failure, publish = self.helper.output_queue.get_nowait()
_queue.Empty
Ran 3 tests in 0.006s
FAILED (errors=4)
```

### D97/D98 対象検証の完了と範囲

同じRust sourceで`desktop-server-v1`は対象lib27件成功（新desktop22件と既存desktop-conversation5件、1709件はfilter対象外）、続く通常soda build成功。対象test compile8分48秒、通常build3分47秒。既存release targetを再用し、WebだけのD98修正後はRustを再ビルドしていない。通常`target/release/soda` SHA-256 `1cd1c2e0d441dce11b2ccf4558680c9558f448cdcbc337ddd3c1d2fbf34540bd`。候補bundle最終entryは`index-BU_K5lnG.js`。

- `desktop-server-v1`: exit 0、769.916秒、log SHA-256 `93ad3f88c9c34f5ba479399e89ccb211537c2e99d6a2fdfd12f032ae84eedcb8`。
- `desktop-browser-v1`: exit 1、41.234秒、log SHA-256 `1e60e2dc524a04bf6179bde6e27c67ec1ded346ad0b1a0731650a5104ecc0562`。
- `desktop-browser-v2`: exit 1、55.307秒、log SHA-256 `b01d0b0f0a611c14f228b8245bac6a84d814372acde0f8dc0ee036ad096e8f8e`。
- `desktop-browser-v3`: exit 0、39.028秒、log SHA-256 `142169f29c9b603bbff78e691c59ca938ae9820953761508bf867c685f4a0c7b`。
- `desktop-remote-report-negative-v1`: exit 1、2.808秒、log SHA-256 `afbc6e9253d68f89294ad6a1ec852fdcd1ca4ba94b858fca837fd8b4a9408a38`。
- `desktop-owner-web-v1`: exit 0、17.574秒、log SHA-256 `f091de684f3e17e76ec5cf4affa4968baefbc051429556f112fa1da68704d656`。
- `desktop-bundle-v2`: exit 0、4.043秒、log SHA-256 `e0fc488eac5ca8bcc6972f1a67867fd21c8c5f9e9010d0eb797a344f69ef4c7b`。
- `desktop-browser-v4`: exit 0、38.218秒、log SHA-256 `cb5ce1ae13241c638472db64c8e6214e201a1b896ce7fd82c366cb41b60c3847`。
- `desktop-source-summary-browser-v1`: exit 0、18.055秒、log SHA-256 `28d30ac90ad98a248e2721b73150372730b749e72b531f5b412e9fa978f22027`。

GUIの切り分け: v1はログイン後WSが接続せず、成功済みfixtureにあるChromium local-network-access許可を揃えたv2で解消。v2はA/Bが同じpane UUIDなので旧Aの可視DOMをB到達と誤認して先へ進み、切替後のstate_read/選択の更新でdesktopが消えた。v3は実B socketの対象行・commit・paint ACKを待つように修正し、D98前の候補でも共有拒否とPTYまで成功した。この差だけから実際の消失原因を遅いfocusと断定せず、focusの遅い再選択は別の所有上の問題として対象試験と静的点検で確認した。

D98の負対照は変更前の実NativeCompositionに対象testだけを追加し、local専用HTTPを呼ぶ次の失敗を確認した。同じtestで修正後のnull/Copilot source・同run変更・退役後late replyと再購読の維持を確認し、切替/viewerを含む16件と候補vue-tscが成功した。

```text
AssertionError: expected "vi.fn()" to not be called at all, but actually been called 1 times
Number of calls: 1
native-remote-reports.test.ts:24:29
Tests 1 failed (1)
```

最終GUI v4は実A/BSSHと原典の設定/desktop画面で、通常認証、双方default-off、localだけの有効化・CAS競合・無効化、B設定不変、実helperの環境不足による終了と再admission（異なるworker一時dir2件）、B共有拒否と操作/未対応機能の無効、共有終了後のA/B PTY入力まで成功。pageerror0。Bの同じpane/runのsource watchはD98前v3の32回から最終1回へ減少した。比較は同じ操作の要求回数で、CPU/latencyの性能測定ではない。原典画面の診断画像をrootが確認した。候補静的assetだけPlaywrightで提供し、実API/WS/Origin/Hostを使う。正式静的配布・CSPや全画素一致の受入ではない。

D98はlocalにも作用するため、既存D96のCopilot手動要約GUIを変更後に1回再実行し、実sodactl report/session-state/runner subprocessから生成・増分・再構築・cacheと同runのsession変更で旧出力を除外し、新入力だけの生成まで成功した。rootがfresh要約の画像を確認した。

実OS Portalの許可・画素・入力・配信中sourceの実OS終了は未検証。worker dir再割当だけでprocess exec/pipe drainを実証したとは言わない。音声/clipboard/files/agent、他OS、T6全体taskcheck、T7正式配布と全画像、最終reviewは未完了。既存受入範囲の進捗率はこの候補checkpointで増やさない。

## D99 CDP実装前のsource事前確認

原典の外部companion3ファイルとMITをtools/vscode-cdpへ無改変で取り込み、Node --check 3件成功。source byte識別は同PROVENANCE.mdに保持する。通常Rust backendがNodeを起動する機能ではない。

- `cdp-source-preflight-v1`: exit 1、20.363秒、log SHA-256 `c8c04e5b16ba8ce6b0ac0a0b77f8974617d0f108af94c28ab269830c7c47647d`。
- `cdp-source-preflight-diagnose-v1`: exit 1、20.26秒、log SHA-256 `cee1895ca2b49f98328412bf0dc149e8d8598acc8763161a3733ec627b4a2945`。
- `cdp-source-preflight-v2`: exit 0、3.556秒、log SHA-256 `858af2490dc512df4569f6a95ffe7717af835c907a2479800bf2c43f7a2ef2d4`。

初回/診断はChromeのSingletonSocket用TMPDIRが.git配下で長すぎて起動前に失敗した。依存ライブラリ欠落ではない。実stderrの先頭行:

```text
[1431010:1431010:1206/180655.876372:FATAL:chrome/browser/process_singleton_posix.cc:313] Socket path too long: /workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/next-native-remote/cdp/gui/run-source-diagnose-v1/source-hdomhi/org.chromium.Chromium.0DZtBQ/SingletonSocket.
```

rootがprivate preflightの結果変数shadowと診断出力を補正し、OS一時フォルダの短い私有`/tmp/soda-cdp-…`へ移した。同じ実Chromiumのport-zero、実file workbench、実`/json/list`、同ポートWSを使い、元toolsのtargets/CdpSocket/CdpCaptureからJPEG2枚、source側CDP ACK3回、viewer-seq ACK2回、800×600、無許可入力0、明示操作後の日本語DOM入力、操作解除後の入力拒否、capture stopと所有Chromeの終了が成功した。偽のDevTools一覧/WSやSodashitsuは使わない。

これはfixture/sourceの成立確認に限る。Sodashitsu Rust relay、device登録/失効、実SSH、採用Vueのcanvas描画、実VSCode/Electron/Windowsは未検証。CDP backend/Web候補は別Terraがprivate patchを準備中で、まだ製品へ適用していない。正式T6全体taskcheckや進捗受入率には数えない。

### D99 Web候補の先行検査

rootが全読したfrozen cdp-web.patch＋v2deltaだけを候補sourceへ適用。別contextがlease/current・active-only mount・async blob/paint退役・forget不明→手動再接続/一覧確認を限定静的点検し、具体指摘なし。sourceにあるだけでまだbundle/配布へは反映していない。Rustのcapability宣言と接続処理は未適用。

`cdp-web-v1`: exit 0、17.923秒、log SHA-256 `e92481c196edaec20ce51908bdf65c510ffed31076e4fbe931f35cee33b78b0b`。新port/protocol4件と変更に関わる切替/viewer17件の合計21件、候補vue-tscが成功。旧Webの全suite/正式GUIの代替ではない。loose作業ファイルにある未提案の探索変更は採用していない。

### D99 CDP候補：適用後の短時間検査

- 凍結Rust base、control v2、device-failure差分を一次読解・限定独立点検後に適用。操作解除の入力世代、失敗した登録解除のunavailable、pending解除時のBusy、実送出時のavailability、Cookie拒否、停止中同shareフレームの破棄を含む。正式T6全体点検とは区別する。
- `cdp-domain-v1`: exit0だがprotocolのjson feature未指定で対象0件。検証成功の件数に含めない。修正した `cdp-domain-v2`（`cargo test --release --locked -p sodashitsu-protocol --features json desktop_cdp`）は1件成功、exit0、26.068秒、ログSHA `a82dc5ee08425146fe4bca8aec19139118b91717b78e1f5b559f92fb4df8f117`。
- `cdp-bundle-v1`: 既存候補Viteビルドexit0、2.913秒、ログSHA `441a42d1681fb51d8a67c1650aaef18cc1273c03815d59fd2b910726b9f3e8ff`。main `index-BGQ6HbWN.js`。通常配布への切替や実サーバー接続の成功はこの検査から主張しない。
- 証跡は既存private command runnerの同label JSON/logを参照。serverの型検査/対象実行・通常bin・実A/BSSH GUIは引き続き確認する。

- `cdp-check-v1`: server/lib+tests型検査exit101、77.757秒、ログSHA `67628c98143508a59b611b8d743221490908e58d60981b086d59d7f4a852afea`。devicesのpool receiver借用とclosureの同Arc moveが衝突するE0505を検出。poolハンドルをcloneしてからstartする最小修正と、新規unused SinkExt import4件の除去をまとめた。behaviorを変えず、修正後の同型検査を実施する。

- `cdp-check-v2`: 修正後のserver/lib+tests型検査exit0、64.769秒、ログSHA `1ffc5cefacbd29467155b1da32dc02fb4aa51ab95111873182d3f6fc892359df`。既存警告は残る。続く `cdp-server-v1` でCDP対象lib試験と通常soda buildを実施し、sourceをその間固定する。

- `cdp-server-v1`: exit101、495.927秒、ログSHA `7ca19c93be4c55df09ac4db53bca1a313fd36ee9a825deebd3db161dcc34a1a8`。コンパイル後の対象8件は7成功・1失敗。登録/停止/再接続の試験末尾でShutdownIncompleteとなった。fixtureが受信したcredential Outを同名JSON変数でshadowし、保持中ClientLeaseをshutdown後まで解放していないことを確認。実socket送信と同様にproof確認・JSON読取後にOutを明示dropする試験だけの修正を行った。productionのlease保持規則は緩和しない。
- 通常bin buildは前のrunnerが最初の失敗で停止したため未実施。`cdp-server-v2` は通常bin buildを先に行い、その後同じ8件を確認する。通常bin完成後は同じ固定ソースのGUIを、試験コンパイルと重複させて待ち時間を減らす。

- `cdp-server-v2`: exit0、665.023秒、ログSHA `2ec4d887a89ed6b6c218eda3cf4a74779b2d2ac50d3aaf816913f21ae8d261dd`。通常bin build後、対象libの8件すべて成功（0.34秒）。bin SHA `0d2ea5a93d2ce77a09ad6f2c169bea112881cb79efcae05eb3698f4a20ea69fe`。
- `cdp-browser-v2`（GUIv4）: exit1、42.125秒、ログSHA `acde686658ce65088e5fa37b2e3f72099f40ce19def3f47a9ab1f7af9b565f31`。実Chrome/実SSHの登録・画素・日本語DOM・fit・停止・再接続・解除はbrowser-observationsまで完了、errorsは0。ただし終了を8秒で打ち切ったため全体成功ではない。
- `cdp-browser-v3`（GUIv5）: 同じbin/bundleで再確認、exit1、66.224秒、ログSHA `d29a2c12b5b54850a1e9d74284d15dfc75d0874de8cedd782b73de98cfa1aa00`。既存stop_aの15秒と各context/peer終了に合わせて最大45秒の条件待ちにし、不変assert/非0拒否を維持。browser操作は再び完了したが、強制終了なしでB停止が約11.4秒・code1となった。A停止とファイル不変・peer終了の後に失敗した。従って待機期限だけの問題として解消扱いにしない。
- 続くGUIv6は同一bin/bundleのまま、B終了失敗時の標準エラー・終了コード・経過時間を伏せ字付きで取得するprivate fixture差分だけを追加。正常終了の判定は変更しない。実OS Portal、実VSCode/Windows/WSL、正式T6全体点検と配布は依然未受入。

- `cdp-browser-v4`（診断fixture v6、通常binは同じ）: exit1、41.151秒、ログSHA `b9feb816adeec4e0408b404bc623f3bc3866f19ff1e0d1681817642c3de54665`。Bのstderrから `ShutdownIncomplete`、10047 ms、code1を取得。
- 一時stage診断: `cdp-shutdown-diagnostic-build-v1` exit0、158.772秒、ログSHA `34689ae833672e694cc03202602418b2586e7e047e31517f1eeba647f96a7fe1`。診断bin SHA `155c755b200cd96b3d50b68fbbd8f538abc145b32321382b0f59c47082a7a579` を私有保存し、直後に元source 2ファイルのbytes/mode/SHAと通常binを復元・別検査で一致確認。本体に診断コードは残さない。
- `cdp-shutdown-diagnostic-browser-v1`: exit1、37.491秒、ログSHA `3c4926fabc2bc05decdf1eaaa7523ddd44e772a91b6031c355161343429a8e6e`。操作は完了、終了stageは `bridge_drained.begin` が最後。connections/各worker/summary/preview/machinesは完了済み、clientsとCDP store/peersまでは未到達だった。診断binでの結果を通常配布の成功に数えない。
- `cdp-regression-negative-v1`: 修正本体を入れず新2試験だけを適用し、元本体3ファイルのSHA/mode一致を確認。exit101、338.356秒、ログSHA `62d02da59cdaee46cf49d8896ae24527a27eb1d43e83c1c221811b7672af8d54`。既存8件成功、退役通知は `retirement observer was not woken by owner close`、初回status失敗は `life.publish(|| ()).is_none()` で想定通り失敗した。負対照test binは私有保持、SHA `6a96c5a9aa4d0e203ea1e2c484c69bea22129a6ef773b02b42ae3ff63d907ea4`。
- D100/D101の本体2修正を限定独立点検後にまとめて適用。`cdp-boundary-fixes-server-v1` で通常bin→CDP対象→共用mux対象を一回の変更後検証にまとめる。Web/protocolは変更していないため同じ検査を再実行しない。

- `cdp-browser-v5`: 修正後の通常bin SHA `4cd4ca5b68f9c095660d3641af2e3e547b2569045650456735ba45100d70e7e3` と同じ候補bundleで、負対照と同じGUIv6/plain fixtureを実行。exit0、30.386秒、ログSHA `17f1eb7aae9c6b87309fd4714ccded78913d1a1c018a96c78fee6b4a743b104f`。実画素/Japanese source DOM/fit/stop/reconnect/forget、外部companion終了、A/B両serverの正常停止、不変ファイル/実SSH child終了を含めPASS。pageerror0、rootは最終画像を目視。診断用stage記録は通常binに含まない。

- `cdp-boundary-fixes-server-v1`: exit0、703.966秒、ログSHA `7ee2f1391dfb97e8d41a8f854b6208d8f9de3deb63415674a29e4605bb078034`。通常bin build、修正後CDP10件、共用mux26件が成功。2件が両filterへ重複するため、serverの一意な成功は34件（実行36件）。正例test bin SHA `5c245d5070bd83b7e00f63821d07c354d61b4548e51f3b0a87172fb0109b9e7c`。退役通知と初回statusの新2試験は同じ負対照試験から成功へ変化した。通常bin/同GUIの終了失敗解消も確認でき、終了条件の緩和や診断コードの残置はない。
- 最終 `aidev verify --strict` と migration-progress整合検査は成功。D99–D101は候補の限定チェックポイントであり、T6全体taskcheck・T7正式配布・実VSCode/Windows/WSL・原典全画面比較・fresh finalは未完了。進捗率は82.7%/67.2%のままとする。別件11WIPは今回の対象から除外する。

### D102 遠隔グラフ・domain先行検査（結合前）
- 対象HEAD a72969e4＋domain-v4実装案と既存fixture型修正。配布server/Webは未更新、GraphAgent能力の広告も未適用。domain変更は利用者向け遠隔グラフ全体の受入ではない。
- `remote-graph-domain-v1`は既存Link literalのUUID→Endpoint型不整合2件、v2はintegration fixture比較2件でcompile失敗。対応箇所だけLocalを明示した。v3は102件成功/1件失敗：nil endpointが更新前decodeで拒否されるため、既存patch helperのunwrapが失敗。nilをdecode拒否として別assertし、ほかの不正更新と非破壊検査は保持した。
- `remote-graph-domain-v4`: `cargo test --release --locked -p sodashitsu-domain` exit0、160件（unit103/integration55/doc2）、9.098秒。実行記録 `.git/aidev-notification-fixtures/local-work-inspection-primary/remote-graph-domain-v4.{json,log}`、log SHA `18ded4c2382653901a377f8f7dd7c984f999335fbe420d5440d94d4182334ee3`。対象crateの既存保存・配置・入力ルールを含む。実行後は対象12ファイルだけrustfmt整形、意味変更なし。
- Rust server/専用lane/Metadata/Web/実A-BSSH・状態表示と配送、T4全体taskcheckは引き続き未了。

D102追加検査: remote→remote未実装の保存拒否を追加し、`remote-graph-domain-guard-v1`でgraph_links84件＋既存integration3件が成功（exit0/17.008秒、log SHA `d2cedb9b02bdf0d39b1cb1e462c750021d06a5bb7e2082859cee968f9d32ba93`）。先行160件へ重複加算して通算件数とはしない。凍結proof境界の別context静的点検では具体指摘なし、Catalog共有ownerの別context点検ではpost-open拒否時のチャネル退役待ち漏れ1件を検出し私有v3で修正中。正式T4taskcheckや実A/Bの成功としては扱わない。

D102結合の短時間検査（2026-12-08）: 全server/protocol案・Metadata共有owner v3・既存Vue接続案を統合。protocol graph_agent実1件成功。最初のserver型検査はwhen_closedの可視性1件で失敗し、currentの閉鎖待ちをruntime内へ公開して修正。`remote-graph-check-v2`: server --tests型検査 exit0/65.024秒、log SHA `351ac99e62a4cd149b77df49eae14925fe802b47d317efc50f662fd8fa8f86f9`。
画面の初回3件失敗は、採用NODE_KEY_REがTSの32桁機器IDを要求してnative UUIDをlocalへ誤分類するため。現在のUUIDだけへ修正し、`remote-graph-web-v2`のgraph33件・Client専用2件が成功。続く型検査でテストのNodeKey推論1件を検出し、const型へ訂正。`remote-graph-web-types-v3`のcandidate vue-tsc/buildが成功（exit0/15.827秒、log SHA `d52f7b338ce7d902ba0b2e8fe024d4aca2fee157114403686600392717ffcbd5`、main index-Tn5vORny.js）。TS側の不具合修正ではなくnative currentへの接続修正。server実行試験/通常bin更新と実SSH GUIは引き続き未実施。

### D102 再開時の診断（2026-12-08、未受入）

- `remote-graph-bundle-v2`: exit 0、5.470 秒。候補 `index-uXeUgi8A.js`。理由 decoder の限定3件と型検査は既記録の通り。
- `remote-graph-diagnostic-build-v1`: exit 0、192.224 秒。診断用 binary は私有領域だけに保持。一時変更2ファイルの bytes/mode と通常 binary の復元を、wrapper と主担当の双方で確認した。
- `remote-graph-diagnostic-browser-v1`: exit 1、58.809 秒。ログ `.git/aidev-notification-fixtures/local-work-inspection-primary/remote-graph-diagnostic-browser-v1.log`、段階ログ `next-native-t4/remote-graph/gui/run-diagnostic-v1/graph-stages.txt`。

```text
A GRAPH_DIAG kick accepted
A GRAPH_DIAG prepare accepted
A GRAPH_DIAG tail error=Busy
[同じ準備/Busyを既存期限内で反復]
A GRAPH_DIAG progress rejected error=Busy
Error: A to B delivery: Error: expect(received).toBe(expected)
Expected: true
Received: false
```

送信権限の検査は通り、local source の material 取得で失敗した。送信先への書込み成功や正式受入を意味しない。cleanup の失敗報告はなし。入力用 process image を明示取得する通常グラフ経路と、直接 `input_actor` を読む mixed 経路の差を一次コードで確認し修正検討中。個別 Busy 分岐はこの段階ログでは区別していない。

独立した `retirement-final-v1.md` は readonly catalog の `peer_ended`・実 channel retirement 試験・空 `remote_nodes` 省略だけを対象に指摘0件。コンパイル・実試験の代用にはせず、T4全体の点検は未了。

`remote-graph-check-v3`: current server と全server試験の型検査が exit 0、64.060秒、ログSHA `04381207357803dba8a0df7b2bd8258b331efff4bdb046d840331a5d6d2e404f`。readonly channel の終了修正、metadataの実HalfClose fixture、空remote_nodes省略がコンパイル可能であることを確認。実試験のPASSとは区別する。

### D102 readonly channel 終了の負対照

`remote-graph-retirement-negative-v1`: readonly Catalog/WatchCatalog の2か所だけを修正前の `when_closed` に戻して、同じ実channel回帰試験を実行した。exit101、303.609秒（コンパイル4分58秒、試験5.02秒）、ログSHA `839ac9ec888d763452702f726de0e3215776d84ceb7fb24744bfaa0d64de9c26`。

```text
thread 'runtime::bridge::service_tests::graph_agent::catalog_channels_retire_after_peer_half_close_without_source_change' panicked at crates/server/src/runtime/bridge/service_tests/graph_agent.rs:165:18:
called `Result::unwrap()` on an `Err` value: Elapsed(())
test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 1759 filtered out; finished in 5.02s
```

wrapperと主担当が `graph_agent.rs` bytes/mode の完全復元をそれぞれ確認。復元source SHA `431a313112365dc15786524b663bd4db6f443709e2aa83da8a6b33a73cc6d2e0`。負対照binaryを私有領域へ保持し、通常binaryは変更していない。修正後の実試験はD103のsource修正とまとめてコンパイルして確認する。

D103の専用入力証明と4経路を組み込んだ `remote-graph-check-v4`: exit0、64.907秒、ログSHA `83c919bed34b1c9579f677f396cb412eb4b2eafc105cbbba9a6670b851646148`。別コンテキストの `review/input-proof-v1.md` はこの差分の静的点検で指摘0件。実送信・競合時の動作は通常binaryの関連試験と実A/B検証へ継承する。

### D103 通常binaryの実A/B検証（継続中）

通常binary SHA `706fb56ad9eee8120643d2651596ee1a3d8f895df518195ec541d693d1f29d8e` を保持して実行。`remote-graph-lifecycle-browser-v1` は exit1/59.615秒、最初のA→Bで期待した入力と一致せず、後続のblocked/停止/再接続/rekeyは未実行。`remote-graph-browser-proof-v1` で同じ通常binaryと既存v5の理由記録を使用したところ、exit1/60.168秒、通知は `failed/unwritten` と確認できた。JSエラーなし、cleanup失敗なし。

```text
Error: A to B delivery: Error: expect(received).toBe(expected)
Expected: true
Received: false
graph_fired: result=failed, reason=unwritten
```

以前の `failed/revoked` から準備・予約後の未書込みへ進んだが、実送信は未成功。根拠なく動作済みにせず、Bの準備/入力受理とAの送信開始を識別する固定ラベルの私有診断を準備した。診断は製品へ残さない。ログは同名runnerラベル配下を参照。

`remote-graph-proof-positive-v1`: exit0、561.474秒、通常sodaビルドと関連server試験 **106件成功**（実試験83.23秒）。ログSHA `b90a659ce4f637fb493b8a120d7a2806234d1b1596e588922abfbb1190730249`。`--test-threads=4` で同一binaryの対象範囲を一度実行。readonly半閉鎖の回帰、metadataの実channel退役、observer喪失、実64pane、空localJSON、通常グラフの保存・取消・所有を含む。前記の負対照0pass/1failと組でreadonly終了修正を確認した。遠隔の実入力は別のA/B検証で未成功のため、106件PASSを遠隔経路の受入に転用しない。

通常テストbinaryは私有 `bin/server-tests-proof-positive-v1`、SHA `cf7c91550a825d98ff7e385739b6b95cb5c0e190617e5ab9aaccd0e801fbd192`。同じbinaryで追加filterを実行できるため、範囲継続だけを理由に再コンパイルしない。

D104の一次診断: `remote-graph-diagnostic-browser-v4` はAでrealm作成・送信・応答受理、Bで入力用観測の失敗を確認。v5はBで `b_observe_busy` が16回続くことを確認した（exit1/58.455秒、ログSHA `3b673ee355275a5f069b0144a041f8c9f2ed0ad0bb640d53cf71df00a4cda8a8`）。個別Busy返却元を細分化した診断ではない。診断用の5 sourceと通常binaryは各build後にbytes/modeを復元し主担当が別途照合済み。

`remote-graph-check-v5`: D104の入力優先とsoft/hard共有寿命の修正を含むserver/試験の型検査が exit0、67.064秒、ログSHA `22944e28a8c639fe83b17d76b0c56294e5f1d4bd18c47f3b77838bfc55455705`。`review/soft-proof-life-v1.md` と `review/input-priority-v1.md` の独立点検は指摘0件。後者の全体監視遅延の制限はD104へ明記した。通常binaryの正例と限定試験は継続中。

`remote-graph-proof-positive-v2`: exit0、475.136秒。通常binary SHA `ecdd0589ba23e5e7740ba47743b4715d5d6022803ffb60a5a2f101728b295b04`、限定6試験成功（0.74秒）、ログSHA `6e92ad07bb3f172abf4667bda61828b94ef189cf0c56d0ad87a8fa12c862baa4`。通常テストbinaryを私有保存し、同じ範囲の全106試験は重複実行しない。

`remote-graph-lifecycle-browser-v2`: 同通常binaryで exit1/58.768秒、最初のA→Bの実入力が未成功、ログSHA `c4e0082c4ca2400016d56bf8f6dd6aae5991d7cfda29bfeba3148fcb69df061a`。後続ケースは未実行、JSエラー・cleanup失敗なし。型・限定単体の成功と実利用の未成功を区別する。aidevのfresh debug round1を開始し、現行差分と失敗証拠だけを新しいcontextへ渡した。原因返却元の追加診断を継続する。

Fresh debug round1 の追加実測: `remote-graph-diagnostic-browser-v6`（exit1/59.403秒、ログSHA `7723d12d2f2e90e5a291124c8ca9ec2459c60f22a79141669301d8c61f375580`）ではBが1回のowner間隔Busy後に専用観測へ成功し、`b_input_scope_error` で終了した。現行候補の観測競合は連続16回から解消したが、WorkBinding取得が未成功。Sourceの一次照合で `binding_scope → read_agent_report → !is_local_session` の決定的Unauthorizedと特定し、aidev debug reportを記録した。

新しい実装contextの専用取得口と2呼出し切替、通常Session拒否の実PTY試験を適用。`remote-graph-check-v6` は exit0、66.462秒、ログSHA `f4f25fe45d3bda80e9135aebf2db2d116e1e295eaadb833edfc07b92ce6ed0f4`。`scopedreview/binding-fix-v1.md` の独立点検は指摘0件。一般のreport権限は変更していない。通常binaryの実送信確認は継続中。

### D102–D105 最終候補の限定検証

- 通常binary `soda-proof-positive-v3` SHA `8b0437e76dcb026f73e6fe85b70b695b56abbe77249e4a61a9526e2412b38a5a`。`remote-graph-proof-positive-v3` はexit0/432.598秒、bridgeの限定2件成功。初回filterはWorkBindingの実module階層に一致しなかったため、同じ保存済みtest binaryから `work_binding_scope` を実行した。`remote-graph-binding-tests-v1` は **4件成功**/0.545秒（新しい専用口でのSession拒否・通常口成功、親遷移、自然終了、logout/移転拒否）。再コンパイルはしていない。通常test binary SHA `b08087f5a3585d851a11210a649db80798ee051712da05e7a811583e09b8fd2d`。
- 通常候補のGUI v3/v4ではdone両方向を各1回確認したが、線の重なりをclickで選ぶfixtureと、blocked画面のcursor位置の不備に停止。原典のボタンのEnter操作と、既存detect/smokeの選択行cursorへ修正した。製品の描画/検出条件は変更していない。v5はblocked両方向まで成功し、desktopの停止導線をdialog用buttonで探すfixtureを修正した。
- `remote-graph-lifecycle-browser-v6`: exit0/74.951秒、done/blocked両方向・pause中3秒0回・再接続後6秒非再送・新しいblocked1回・rekeyの線/位置を確認。ただし画像にB切替の失敗toastがあり、当初の最終assertでは実選択まで保証していなかったため、このrun単独をB選択の受入に使わない。
- capability負対照 `remote-graph-capability-negative-v1`: 旧modelに新しい現行13件の試験だけを追加して **10成功/1失敗**、exit1/1.000秒、ログSHA `98ed2c78d938d4f521c706ac30d08d043442187b474b1c467b565c4ff607fa82`。

```text
Tests  1 failed | 10 passed (11)
Caused by: Error: machine_unavailable
Serialized Error: { code: 'machine_unavailable', reference: null }
```

- `remote-graph-capability-positive-v1`: 現行graph-agent-v1だけを一覧に追加し **11件成功、vue-tsc、候補bundle成功**。exit0/15.177秒、ログSHA `d584d6805d89290e41b137aaa668eee9718f622312601ba0893f54e3a5f28e04`、候補asset `index-CiZA3iwo.js`。`scopedreview/machine-capability-v1.md` は静的独立点検0件。
- **`remote-graph-lifecycle-browser-v7`: exit0/73.885秒**、ログSHA `5377c1bf1b17dbe1e2456e5d9d0a3795bd48cc2b0a84a516e30bd3049ef72161`。同通常binaryと上記bundleで全既出経路に加え、Bの実workspace行aria-current・仮行消失・machine open成功と、B選択後のA所有graph/rekey後の線2本・配置保持を確認。JSエラーなし、正常終了/子reap/fixtureファイル不変のcleanupも成功。実SSH/PTYに対して認識用fake Codex画面を使用し、実Codex CLIの提供者全体試験とは区別する。

実行コマンド/exit/elapsedとログは `.git/aidev-notification-fixtures/local-work-inspection-primary/<label>.{json,log}`。GUI最終成果物は `next-native-t4/remote-graph/gui/run-lifecycle-v7/`、再現に使う私有fixtureは `machine-selection-diagnose-v1/check.mjs` と `gui/machine_graph_fixture_v4.py`。候補bundleを経路置換しており、T7の埋込配布smoke/全画素比較と正式T4全体点検は未了。B↔Cの両側remote、remote監督/承認代理も残り、全体進捗82.7%/完全67.2%は据置き。

### D106 両遠隔Triggerの接続（検証中）

- `remote-pair-short-v1`: exit0/30.429秒、domain graph_links **84件**、candidate graph **24件**、vue-tsc成功。通常Triggerの同machine別pane/別machine、done/blocked、保存読込、同pane UUIDの名前空間、自己/重複/未登録とremote監督・承認代理拒否を確認。ログSHA `0e9a153d91dcab6a47b5fa92eda9f00590f5c6ff8385a01ae9e180ed6b7b21ca`。別の単体panel用4ファイル基盤は適用せず、既存の実GUIへ集約する。
- server `remote-pair-typecheck-v1`: exit0/69.504秒。独立backend限定点検で、二つ目のmachineのlock待ち中に一つ目のproofが期限切れになる場合を1件指摘。両lock内のpublish直前で両expiryを再確認し、実thread/mutex競合で期限超過する試験を追加した。新機能開発中のguard精密化であり、全guardの変異・全量再試験を追加しない。
- 修正後 `remote-pair-typecheck-v2`: exit0/63.968秒、ログSHA `fa787a106b5e26121ffe68b0d369874e9b8c6fba7a24cd63059978586372db6b`。domain/Web限定独立点検0件、backend修正差分再点検0件。これらはT4全体のtaskcheck/fresh finalの代わりではない。
- `remote-pair-fixture-startup-v1`: exit0/17.094秒、保存済み旧候補binaryでA/B/C・4実PTYの起動/終了と新driver構文を確認。これは新規配送の成功証拠ではない。ログSHA `3e4e3a436910dbaca165f0383af7290babc4d25d51b413bb0bcdbf41c0dd57fc`。SSHはOpenSSH client/Paramiko endpoint、agentはPython模擬Codexである。
- 通常新候補buildと限定unit、認証済みTail/Deliverの実GUI、既存A↔B経路は継続中。T4・正式配布・全体進捗率は未更新。

D106追加実測:
- `remote-pair-positive-v1`: exit0/579.707秒。通常soda、server限定**22件**、candidate bundle成功。source freezeのまま一度実行。新しいsample共有laneの外側thread期限、異機器のlock待ち後のexpiry、Tail一回受理・予約前拒否・実予約後許可/ルール失効拒否、既存graph delivery/observer loss/GraphAgent role/channelを確認。ログSHA `5e2fdd9f12a65302bc05ab90e723638ca552b641dcd1bebc3eaef4256f725cf6`。
- 保存した通常binary `bin/soda-remote-pair-positive-v1` SHA `7773a23236ba3b3875bb05af0bafdf49aa17677825ebacf3c564103fb6684f75`、test binary `bin/server-tests-remote-pair-positive-v1` SHA `10ed078710b556e850a4d0e82229e2ddad14f8b5656b5dcbb06ce65a8a06ed4a`。candidate entry `index-CJ5WRvgR.js`。
- `remote-pair-regression-ab-v1`: exit0/77.760秒、ログSHA `229257ec38903a152f63ed1b03113385b4844ce597f2edaf553f7aa13ac3aec8`。同新binary/bundleで従来A↔B done/blocked、pause/再接続baseline/新規blocked、rekey/機器切替とA所有を再確認。
- `remote-pair-gui-v2`: exit1/55.546秒。登録後の全remote nodeがCodex/状態不明となり、配送前に停止。rootが画像とdetect.rs206–218を照合し、fixtureのidle出力markerがprompt+2（footerの下）で正規のcomposer条件を壊していたと特定。製品変更せず、private v3でmarkerをprompt-1へ移し、Tail3行（marker/composer/footer）の期待値を明示して再実行中。JS/cleanup失敗なし。

- GUI v3ではB→C出力転送、C→B blocked、同B→Bの実入力と成功イベントまで確認。上限到達したB→Cに追加completionが発生すると正規のskipped/limit履歴も残るため、全履歴件数=成功回数というfixture期待値が誤りだった。v4はsent件数/本文とusedを一致させ、追加履歴はused==limit時のskipped/limitだけ許可する。製品変更・再buildなし。
- 最終 `remote-pair-gui-v4`: **exit0/69.702秒**、ログSHA `79b5842812ecb75b9c6480104a2fc662c8d3d4886c67373f45ebfdcf02ea90e6`。採用Vueから3ノード登録・3線作成、B→C done+3行の実Tail（marker/composer/footer）、C→B blocked、同B1→B2 doneを確認。B再接続後6秒は実入力不変、次の新規completionでB2へ一度追加、計4sentをブラウザ受信で確認。PTYは期待するbracketed paste+Enterの全bytesに一致、無関係pane0、Aのusedと履歴一致、B/Cの保存graphは空。画像・JSエラー0・通常終了cleanupを確認。これはGraphAgent認証済み実通信と同一lane二端点の利用証拠であり、実Codex provider/sshd/正式埋込配布の受入ではない。
- scoped点検はdomain/Web0、backend1→修正再点検0、fixture静的0。T4全体taskcheck/cross/fresh finalは継続。次はremote監督・承認代理、T6残差・T7正式配布であり、全体進捗率は据置。

### D107 遠隔監督通知（検証中）

private提案の独立点検でlocal配下削除のpublication後/reconcile前の物理送信競合と、catalog pane label未採用を各1件特定。Sourceの同期境界でlocal実在確認・group gate・remote proofを保持し、既存のcurrent catalog publicationからlabelを取る修正を適用し、修正再点検0件。`remote-supervision-short-v1` はdomain graph_links **86件**、Web graph **25件**、vue-tsc、server --tests型検査を成功した。実行receiptを参照し、実配送・通常binary/配布受入とは区別する。

### D108 遠隔承認通知（検証中）

- private独立内部点検0件。`remote-approval-notify-short-v1`: exit0/196.593秒、domain graph_links **87件**、Web graph **27件**、vue-tsc、server --tests型検査成功。ログSHA `00c79886ddc89e5ccf1d00751c3caa409f4d9eecb4c3a86741500e0522022566`。遠隔notify全方向/保存/edit/rekey、delegate拒否、pane UUID fallback/no-replyとknown blocked roundの検査を含む。
- D107の正確な短検査receiptはexit0/147.635秒、ログSHA `c97108b0ebd3d597ed255e3eafa3c9d23ad4234d88739e3302c88da90bacd4b6`。監督用fixtureの起動/公開rename/終了・driver構文は保存済みD106 binaryでexit0/17.083秒（log `bb68ee26fb4520462e7831a2bc6363a343a6b2fbdedec85a1994e6eb32718e62`）。新監督/notifyの実配送の証拠とは区別する。
- rootが通知GUI v1のdirty form取り消しを既存Vueへ照合し、nativeの「変更を捨てますか？」確認を経るv2へ修正。GUI監督v1/notifyv2の静的限定点検0件。D107/D108の通常binary+server限定試験+候補bundleを `remote-graph-notices-positive-v1` にまとめて実行中。実GUI・正式配布・T4全体は未受入。

- `remote-graph-notices-positive-v1` は通常cargo build段階で1000秒の実行期限に達しexit1/1000.114秒（log `95166094c3132c80a87c8a24dda0590cd96fd0620a48b1996814db8c8c6c54f7`）。Rustコンパイルエラーなし、serverlib試験・新bundleは未実行。tool hostにもtransport timeout/置換が発生。残存cargo/rustcなし、通常binaryは保存済みD106の7773a232...のままを確認。source/flags/targetを変えず、既存release targetとcacheを維持しCargo並列度2・実行期限1800秒のv2で再試行する。正式成功とは計上しない。

### D107/D108 通常候補・実配送と未解決の既存試験

- `remote-graph-notices-positive-v2` はCargo並列度2、同じrelease target/source/flagsで通常build（5分27秒）とserver libtest build（16分47秒）が成功。限定36件は35成功/1失敗、exit101/1384.507秒、ログSHA `fe7b0812176ddc6ca5281e25f9d813088f3f4ebf216cae20ee1d03693273e344`。失敗は `graph_approval_waiting_for_a_working_target_is_cancelled_by_source_resolution` の理由 `source_changed`、期待 `resolved`。この失敗により末尾のViteは実行していない。
- 通常binary `bin/soda-remote-notices-positive-v2` SHA `cca7bb87437d9225ea1a5a6f8cd2730021083cd614b7b638ad165b6adbe7392f`、通常test binary `bin/server-tests-remote-notices-positive-v2` SHA `7280177ba6bdfca01e21136d77f882f3d04b8514bb4673f7b726ba43c41b0143` を私有保存。`remote-notices-web-snapshot-v1` は候補bundleと不変なGUI用snapshotを一度作成しexit0/5.384秒（log `a44bc2e71ea364cf0c957b3ebc7c699973b8a60a14a48354d1260b57e2b9c298`）。Rust埋込配布の証拠ではない。
- `remote-supervision-gui-v2`: **exit0/59.976秒**、ログSHA `06321973bfedc57c3331c4a7471f0c71a8ef7551168b26cb2196ac3d2fdd97f5`。保存済み通常binaryと不変snapshotでB1→C/同B2→B1の監督通知全bytes、current pane label/kind/machine UUID、browser2sent、used0とA履歴previewを確認。working6秒は送信0→idle後1、B/Cの物理transport再接続後6秒は非再送、無関係pane入力0、B/C保存graph空。プロセス再起動の確認とは区別する。
- `remote-approval-notify-gui-v3`: **exit0/85.333秒**、ログSHA `3ba48e355a5ba84abc9f4b81704968886a811ad0f5c67092bc3f42e96f0d9ba3`。同候補でremote delegateはフォーム拒否/mode維持/API未送信、B1→C/同B2→B1 notifyは4行Tail+no-replyの実PTY全bytes、browser2sent/used1/A履歴/B-C graph空を確認。同round5秒非再送、target working中にsource解決で0とskipped/resolved、次roundでwaiting→target idle後1も確認。両GUIはrootが最終画像を確認しJSエラー0・正常終了。SSHはOpenSSH client/Paramiko endpoint、Python模擬Codexの実PTYであり、実provider/sshdの受入ではない。
- 既存試験の理由差は通常candidate単独でも再現（`remote-notices-reason-isolate-v1-candidate` exit101/9.756秒、log `693ba79c60d1b887352d49d2f49a33f9ce97938d70e38ae2c6bc2a6ff3bd02c7`）。保存済みD106 baselineは同filterが2回成功（7.342秒/6.683秒）。期待値を緩めず、観測なし/actor変化/期限切れを区別する一時cfg(test)診断を採取中。診断は製品へ残さずbytes/mode復元と通常binary不変を確認する。T4全体・正式配布・全体受入率は未更新。

D109診断・限定修正:
- `remote-notices-reason-diagnostic-v1`: exit0/958.137秒、log `2263989316ead9d1b7e01278fddcf2d4c832805e1357712f6eb65e490c612193`。一時cfg(test)版の該当試験1件成功。保存した診断test binary SHA `eb415eaeb8e6cf2b9532488e6adf5dad4c3791a8f4b13a845c8904af3bff7325` は診断専用で製品受入へ算入しない。3ソースのbytes/modeと通常binary不変を独立再確認。
- `remote-notices-reason-diagnostic-v2`: 同じ診断binary・trace有効、初失敗で停止してexit101/9.501秒、log `41e39b69473dd48086ff9eb7aaf9c31a9fa01d2241df54d857ebfda8d7a3308f`。sourceの同actor/blocked1（63868.975）→None（63869.481）→同actor evidence None→Idle（63872.994）を確認。expiry/error/actor差の記録なし。NoneがSourceChanged取消を生むが、revision/Stale等の具体的な内部経路は未確定。
- 独立内部点検の自然出力fixture案を採用し、期待値は維持。`remote-approval-source-output-positive-v1` で通常test build/該当1件を検証中。既成功の35件と同じ製品GUIを繰り返さず、当該試験と必要な近接範囲を保存済み通常test binaryで検証する。

### T6 保存済み遠隔WebプレビューのA通常再起動

- `preview-restart-gui-v2`: **exit0/32.859秒**、ログSHA `8a0f4225a3db01548eb7a370f8dd62dfeed53222f7aeda1ac0bf574e6a307806`。上記保存済みCCA通常binaryと不変candidate snapshotを再利用し、製品変更・再buildなし。rootが固定TS viewerTabs全体と採用store、現行viewer/pane_open/preferences、既存fixtureのrestart/停止を一次照合し、Solの計画とTerraのprivate driverへ反映した。
- 隔離Aの同state/envで通常停止→再起動し、Bのプロセス/PTY/run/登録appを維持。Aの保存行UUID・machine/workspace・名称が同じまま復元。古いscoped socket/frame/runtime viewerの退役、非表示中readyの旧CLIが非成功で終了し旧requestへのacceptなしを確認。その後fresh通常認証・実B行aria-currentと実PTY描画、fresh helper/watch/runtime viewer/requestで一回acceptし、実iframe/HTTP fetch/WebSocketを再表示した。
- 削除後frameなし・unwatch・B viewerなし・A行削除とB preferences不変を確認。pageerror0、両サーバー/fixture正常終了。rootがfresh-app.pngを確認。受信メソッドとrequestはsocket個体別に対応させ、同じserialを再起動前後で混同しない。
- 保存行は1件であり複数行の順序は未検証。旧helper資格や旧offerの直接照会、初回ブラウザ許可、実provider/sshd、T7埋込配布の受入へ広げない。D93/D95の候補証拠を補い、T6全体・正式配布・全体受入率は未完了のまま。

D107–D109 チェックポイントの最終結果:
- `remote-approval-source-output-positive-v1`: **exit0/941.919秒**、log `faf75474cd709a23900f04a75ed95d27faf3aa64d0cb658ddc55ec56b8578659`。同じrelease条件の通常test build後、修正した承認取消試験1件成功（6.89秒）。通常test binary `bin/server-tests-remote-notices-positive-v3` SHA `fcb290b01dd40597234d13ca8d8a8f4d5674cb7b9e4fab76e1dc26d3eb2357ff` を保存。
- `remote-approval-source-output-repeat-v1`: 同じ保存済み通常test binaryで2回追加成功（6.88/6.87秒）、exit0/13.879秒、log `207546b1432620720cdcbfa5490428fda2a0ef6bc7fe968e15d98047aaa94ccb`。期待resolvedと履歴/非入力のassertは維持。先の35成功と合わせ、限定36ケースの未解決失敗は解消。fixtureだけの変更であり、通常製品binaryのCCAと既成功の通知GUIはそのまま有効。全36を重複実行していない。
- owned Rustのrustfmt、差分、aidev strict/coverage、進捗台帳整合が成功。別件11WIPを除いて作業ブランチのチェックポイントへ記録する。遠隔delegate・T4/T6全体の独立点検・T7正式配布/cross/fresh final/main統合は未完了のまま、次へ継続する。

### D110 遠隔承認代理（型検査・短試験中、未受入）

- private protocol-v1/runtime-v3をrootが一次コード読解し適用。domain/Vueの遠隔delegate拒否は維持。phase/所有の独立点検で4指摘を修正し、その修正差分再点検は0。既存fixtureによる実channel peer close/exact key再登録の試験案を追加したが、まだ実行していない。
- `remote-delegate-short-v1`: exit101/171.907秒、log `34940fea1eb1b3e44ff04c6b778b1ee1475548bf3fdae18cca98a9481784ef4f`。新capability wire1件/Web machine11件成功。protocolはjson feature指定不足で0件のため成功件数へ含めない。server lib/libtestはbridgeから呼ぶlock_observedの可視性E0624で失敗した。
- methodの可視範囲を既存GraphSelectionと同じruntime内に揃え、guard/権限条件は変更しない。未使用追加importを除去し、json feature明示のprotocol試験とserver --tests型検査をv2で確認する。まだ通常binary/実代理byte/GUI/通信枠・衝突/A停止は未検証。正式T4と配布の受入は継続する。

D110短検査の修正後:
- `remote-delegate-short-v2`: **exit0/156.360秒**、log `af8c1f2a3964cb709a1fa56d6a3670307d8f225fabc327006f2edf5b60ae2963`。json feature明示のprotocol graph_agent **2件成功**、server lib/libtestの型検査成功。v1のwire1/Web11成功は変更していないため再実行していない。
- peer close試験の追加独立点検で、手元のmux retirementは相手workerのdropより先行可能と確認。rootも既存mux driverの記述を一次確認した。cfg(test)の完全RecipientKey読取りでB Hub上の実不在を待ってから、同じキーの次のDeliverを一度だけ行うv2へ修正。これは製品RPCではなく、固定sleepや不明な配送の再試行は加えない。実行前に型を再確認する。

D110入口接続後の短検査:
- `remote-delegate-short-v3`: **exit0/220.312秒**、log `291fd32effb7664a36489ef94b828da87935333ad25d73c36bc45faf68ee0f14`。domain graph_links87件、Web graph remote/core24件、vue-tscと新しいcfg(test) Hub probeを含むserver lib/libtest型検査が成功。誤って列挙した存在しないowner試験は実行件数に含めない。
- `remote-delegate-web-snapshot-v1`: **exit0/7.931秒**、log `66ccc58a3486009a63288e48695cdfbc6ccca6df8565692471fcbf302c54f74c`。未実行だった既存limit3件だけを追加成功し、合計Web graph27件。候補bundleと不変なdelegate-candidate-dist-v1を保存（entry index-B_Xx4aq3.js）。正式Rust埋込配布ではない。
- GUI v2の構文と、保存済み旧通常binaryでのA/B/C・4実PTYの起動/正常終了だけを `remote-delegate-fixture-startup-v1` で成功（exit0/17.459秒、log `886757b15cc8688489071c60b3172bace8a209dd3288108751444f64a78d725a`）。代理返答はまだ実行していない。実通知のofferとGraphAgentのCommit ACKを照合してからCLIを一度呼び、資格やフレーム本文は証跡に残さない。
- rootが既存realm/linkの実コードを照合し、realm closeはactor失効だけでsource側の最大60秒readを直接閉じないことを確認。承認元のArm/Decide待ちにactor終了監視を加え、受理済みキーの結果所有を維持する最小修正と実realm終了の代表を準備中。これを解消するまで重いbuildを開始しない。

D110 realm終了の限定修正:
- source Arm/Decide待機とrecipient Commit待機でactor終了を監視し、受理済みsource入力はrevoke後も同じfutureを回収する。rootがrealm/link/mux実コードを照合しprivate v2を適用、限定独立点検0件。実試験はArmed後60秒待機中にRealmCloseし、client stream保持のまま5秒以内のserver側close→drop/retired→新realm Catalogを要求する。Arm前/recipient Commit前/受理入力中の全interleavingをこの一件で検証したとは扱わない。
- `remote-delegate-short-v4`: exit0/95.688秒、log `564afaeaf35973a31bc37d5c37955f492fa9cf57f5135869a01a811793426d95`。server lib/libtest型検査成功。既存警告あり、実libtestはこれから。
- 実Hub上のRuleState/hostedの同一offer衝突は、既存fixtureに本物のmixed original proofとpending reservationを生成するhelperがなく、predicate試験だけで両登録順を受入済みにはしない。private namespace-tests-v1/README.mdへ不足と最小後続案を記録。T4全体の未検証として維持する。
- 同じsourceを固定して `remote-delegate-positive-v1` の通常server libtest対象群→通常soda buildを開始。GUIは候補snapshotを使い、正式埋込配布とは区別する。

- `remote-delegate-fixture-startup-v2`: exit0/16.964秒、log `20f8b9287f99c72769561dcca794385706672c5020432b8337c1d530efb9880a`。private GUIv3のPython構文/Node構文、旧保存通常binaryでA/B/Cと5実PTYの起動・通常終了を確認。代理返答の証拠ではない。v3はB→C/同BにA→B/B→A混成を追加し、rootがv2との差分とcurrent local node key/endpointを読解。B→AのArm ACKはA側Active処理前の可能性があるため、単一CLI成功時のadmitted pathのみ証拠とし、早期失敗をretryや確定製品不具合にしない。

D110 初回通常server実行:
- `remote-delegate-positive-v1`: exit101/922.722秒、log `41b0070225573f68cf33377fa76fcd23f31eb0b9224aff49b996283a3c3f9cd6`。通常test build14分34秒、45件43成功/2失敗。保存通常test binary `bin/server-tests-remote-delegate-positive-v1` SHA `3e13d34e08d3cbeb91f4f708b7678af489f398644d7dc59e48682779727e97b8`。失敗のため続く通常soda buildは未実行。
- `remote-delegate-failure-isolate-v1`: 同binary/新隔離環境/バックトレースでexit101/0.257秒、log `a360bb27fc0a5017c9c1cb737999f9821c5b4693f285b2ce16c009b4694fa494`。失敗2件はどちらもdelegate_sample→receiveのConnectionReset、0.19秒で再現。初回filter表記が実関数名と違い未実行だったapproval_origin_requires_same_lane_epoch_link_lifetime_and_complete_runを追加成功し、再compileなし。
- rootがB handlerと通常Observer::openを直読し、test helperがObserve/Baselineを省きfirst Sampleを送っていたことを確認。first Sampleは明示拒否される正しい動作で、realm/cleanupの対象assert到達前のfixture失敗。Observe/Baseline/Changedと正しいSample照合、case中observer保持を最小修正する。43成功の変わらない既存群を再実行せず、修正fixture2件を通常testで確認する。
- 通常soda buildを別recipeで開始して、GUI候補による追加の機能診断と次のtest buildをまとめる。未解決失敗を受入済みとしてコミットしない。

- `remote-delegate-normal-v1`: exit0/550.945秒、log `bf067e94748d69d3e4a04df3848c5e802e71a3cdf6b482d83adc0c7a45e44641`。通常soda build成功。私有保存 `bin/soda-remote-delegate-positive-v1` SHA `795d39d0d9c6caa53f5f79dda82a1f1f8f78c69ac094b66de47438370f4bc681`。その後cfg(test)のdelegate_sampleだけをObserve/Baselineと観測stream保持へ修正しscoped rustfmt。限定独立点検0件。通常製品処理の変更なし。short-v5型検査と同じ保存binary/候補snapshotのGUIv3診断を開始、実結果は未確定。

D110 GUI候補での応答寿命問題:
- `remote-delegate-short-v5`: exit0/89.522秒、log `3c60ba5994e8711ca6e485b3d0e08c3f8433e979ce06aab4de25a4b22134231a`。Observe/Baseline fixture修正を含むserver lib/libtest型検査成功。実fixture2件は再build待ち。
- `remote-delegate-gui-v3`: exit1/65.254秒、log `0a1ba0d9c8a2f8538e2b767b53f2a690077c48aac4bbfcf7c7961dde586a85e3`。通常795d候補と不変delegate snapshot。B1→Cの613bytes通知は全量受信、一方browser graph_firedはfailed/write_unknown、返答CLIは未発行。他pane入力0、pageerror0/正常cleanup。候補未受入。
- rootがClientLease::drop・GraphAgent handler・recipient input/proofを直読し、唯一のleaseをinput futureへmoveし終了後にclient登録を失う構造を確認。DeliveredRecipientProofはgrantだけを持ち、以後のApprovalDeliveredの物理fenceが拒否される。旧Deliverはworkerへcloneを渡す。recipientへcloneを渡して元leaseをexact row cleanupとmux退役後まで保持・明示dropする最小修正を適用。限定独立点検も原因と修正範囲を支持、source側はRemoteSourceAuthorityがleaseを保持し同じ漏れなし。ログだけがdropを直接traceしたとはしない。
- `remote-delegate-short-v6`: exit0/89.447秒、log `870228bc314297fa5dce50f5461f2276ef5339df0c432390a1fe28d8cf3582ca`。修正後server型検査成功。remote-delegate-positive-v2で当該fixture2件→通常soda buildをまとめて開始。source固定中。GUIv4は同4ケース/同assertのまま診断段階とブラウザのfailed配送の即時検出を追加し、matching通常v2で再確認する。旧795dのGUI失敗は寿命修正前の実例として保存する。

D110 対象fixtureの承認round前提:
- `remote-delegate-positive-v2`: exit101/823.92秒、log `9f19a4bb1385652e27c934c8bd58bfe46f3407bc7f9bad1d3a32c3801f0d52e7`。通常test build13分23秒、対象2件はどちらもdelegate_sample:397の10秒timeoutで失敗。realm/recipient cleanupの対象assert到達前。続くnormal buildは未実行。保存通常test binary `bin/server-tests-remote-delegate-positive-v2` SHA `87a0f27f9bacc262c7b844206f142288c9888cf74015c2b75a453b8ea395525f`。
- 独立原因点検後、rootがtracker/timeline.rs全文とdetect.rsを直読。初期Approval::Unnumberedと3秒grace、通常画面(ScreenIdle/Working)を確認後に限るCleared→Blockedの番号付与を確認。fixture sourceは起動からblockedのまま、報告だけでは通常画面の観測にならず、番号付き承認を要求するhelperの前提を満たせない。実際の途中sample値は未採取で、他要因が同時にないことまでは断定しない。
- 既存switch-to-approvalもoverlay用でYes選択・4行/カーソル条件を満たさない。既存shared scheduled_fixture.pyにswitch-to-full-approvalの3行だけを追加し、既存show_blocker()を使う試験案を準備。全paneをcomposerへ、同一Observe laneで実Idle確認→full blocker→Blocked+roundを待つ。期待値/10秒は維持し、生成時string replaceは避ける。限定独立点検中、normal build終了後に適用。製品の検出・round判定は変更しない。
- lease保持修正の通常binaryを独立recipe remote-delegate-normal-v2で作成中。GUIでの実利用診断とfixture修正を先行し、追加の重いtest build前に前提を照合する。候補未受入・T4未完了を維持する。

- `remote-delegate-normal-v2`: exit0/509.606秒、log `a66ffbf1666ec3f3a220c690c54c0b45f10bed4d16c52b82cd2df3069ca88b60`。通常soda build成功。保存 `bin/soda-remote-delegate-positive-v2` SHA `01c18a8b0b5deade092670ad0715df44e25dcacf45dbbb0c620123062627ddfb`。旧795dとの差はrecipient leaseの保持修正（その他はcfg(test) fixture）。
- 通常build終了後にIdle→full blockerの試験修正を適用。所有対象にcfg(test)共用scheduled_fixture.pyの3行を追加（31paths）。既存overlay分岐不変更、Python AST/scoped rustfmt/diff check成功。timeout失敗には最後のsample sequence/evidence/has-roundの安全なenum情報だけを表示し、本文・資格・実環境情報は出さない。short-v7型検査と保存01c18通常binary/不変snapshotのGUIv4診断を開始。

D110 actual一byte経路の二重ロック:
- `remote-delegate-short-v7`: exit0/83.189秒、log `14d9b2fffa12810057d16ca1fe2b37e9de113a93aec5cdf9fd7e527aed346b3d`。Idle→full blocker/失敗時の安全なsample診断を含むserver lib/libtest型検査成功。
- `remote-delegate-gui-v4`: exit1/40.852秒、log `9ff46133cf8253d3a74551ee496dfb1f7ace7ef5b4704604669fbeeadcaa6dbe`。01c18通常binaryでC全量613bytes、browser sent、recipient Commit ACKまで成功。6.2秒後の一回CLIはcode1/source入力0、他pane追加入力0、pageerror0/正常cleanup。短期限だけの原因とは断定しない。
- `remote-delegate-gui-v5`: 同じ01c18で別の隔離インスタンス、待機だけを除いて一回返答。exit1/34.527秒、log `5db6a9a84e80ea01e1f5eb6e8fbab03fcfc9034231c958d5fc7231740b4e295b`。CLI InputUnwritten、B response phases prepared/armed/result、C delivered/committed/decision。source0 bytes/notice613、CLI再試行なし。この切り分けは遅延機能の受入ではない。
- rootがowner.start_remote_approval_reply、PTY write_ready、OutputStamp::with_currentを直読。guard_same_outputで同じcounters/epochを設定した後、write_readyがoutput_epoch mutexを保持してcallbackへ入る。追加remote callbackで同じstamp.with_currentのtry_lockを再度行うため必ずNoneになり、step.performに到達しない。準備時のstamp/画面/同一image/手入力照合とPTYのepoch/FIONREAD/期限/preflightを保ったまま、物理callbackの重複try_lockだけを除去した。既存local approvalも同じPTYガード下でstep.performを直接呼ぶ。限定独立点検が原因とガード維持を確認。
- `remote-delegate-short-v8`: exit0/93.731秒、log `6ab872a0b19297cba39413bf74644806e89ca5a97bc219d65dd128a7798980df`。修正後の型検査成功。通常server normal-v3を作成し、先に実利用5ケース（4positive/初回6.2秒待機とsource画面変更後0byte）を診断する。追加の重いlibtest前に残る製品問題をまとめ、同じ43成功群は再実行しない。

D110 修正済み通常v3と遅延/即時診断:
- `remote-delegate-normal-v3`: exit0/519.689秒、log `ac0288556cd9449db572a084f75eac7ad0408c59be1cb87c5594b275abcecc4c`。保存通常binary `bin/soda-remote-delegate-positive-v3` SHA `00cf0da6ea31a1465f5726cd3c66da15172add827cf486b42e3b48cfb7ccdca1`。lease保持・物理callback重複ロック修正を含む。
- `remote-delegate-gui-v7`: exit1/40.396秒、log `d69ca36b9640214580d4a35b80afe18392a04d961a3f38de91505cb99b0cc83c`。通知613bytes/browser sent/Commit ACK後6.2秒の一回CLIはApprovalUnavailable。B prepared/armed、C delivered/committed、Decision未観測、source入力0、正常cleanup。遅延返答は未受入。
- `remote-delegate-gui-v8`: exit1/61.279秒、log `e346d688d787938e9507568f020b55f7d2ff79f9b9a8b56c6201781c2c8b448d`。待機を除いた追加診断版は最初のnotice待ちで失敗、CLI未発行/全capture0/正常cleanup。早期失敗時のphase採取がなく、即時キー修正の成否は判定できない。同じ修正済みbinaryに対し既知v5 driver/fixtureを変更せず、新しい隔離artifactで即時経路を確認する。
- 遅延のstatic点検ではrecipient Commitがactive deadlineへ更新、CLIがfresh pinを取り直すことを確認。graph observationの5秒鮮度条件等は候補だが実際の拒否箇所未採取、原因とは断定しない。guard/timeout緩和は行わない。重いlibtestの追加buildは実利用側の切り分け後にまとめる。

- `remote-delegate-immediate-v9`: 既知v5 driver/fixtureを変更せず00cf通常v3で実行、exit1/60.344秒、log `9943887d885a3e1a2ea06313418de0893ca3797dad1433bbd1c4adce6ef3fc6e`。最初のnoticeで失敗、返答未発行。追加phase計測だけが早期失敗の原因という仮説は支持されない。
- `remote-delegate-gui-v10`: v5のassertと待機を維持し失敗時のsafe phase/browser配送結果だけ追加。exit1/80.734秒、log `a3db47636473eaabf9d42fd1fd455c3ad9681edffc8920f1a9033263d9473a11`。B1→C approve・同BのB2→B1 cancel・A1→B2 approveは各一回CLI成功/正しい1byte/重複拒否/他pane不変/history/used1まで通過。第4経路B1→A1は粗いdelegate段階で失敗しCLI未発行、graph_firedは3sentだけ。4経路全受入や遅延受入にはしない。connectの細分診断とremote sampleの安全なevidence/round計測をprivateに準備する。
- 43既存成功+origin1成功を再実行せず、修正済みfixtureのpending realm終了/recipient peer終了の2件だけを `remote-delegate-positive-v3` で開始。コンパイル中は製品sourceを固定する。

- `remote-delegate-gui-v11-delayed`: exit1/40.895秒、log `e4e6b5486632a642e1b787a723d21d01a23a921c0aab40a1f30a9626b2b536b6`。6.2秒後ApprovalUnavailableを再現。直近の実専用SampleはB1 blocked/round有/age212ms、B2 idle/257ms、C idle/313ms。Commit ACK後も観測は継続し新鮮。古い観測だけを原因とはしない。
- `remote-delegate-gui-v11-local-first`: 新規隔離instanceでB1→A1を先頭に実行、exit0/35.561秒、log `ab115059bfb0e3d4103a024c4a024ffadf7eb3f55b89fbcd80d44b76c56a811b`。一回cancel/ESC1byte、duplicate拒否/他pane不変/同history/used1/正常cleanupが成功。通常v3で4経路は個別に成功したが、遅延とsource変更は未完了。v10での4経路連続の失敗を解消したとは扱わない。
- rootがBindingScope.publish_run→Target.with_current→GraphDeliveryProof.currentまで一次照合。DeliveredRecipientProof.bindingに最初の4秒input-proof由来Targetが残り、fresh pin取得後もadmitで元deadlineを検査する。source freshもoriginal.bindingをcloneしており元Tail4秒を再検査する。長期offerを旧pin/旧input期限の延長で実装せず、元run/selectionのidentityと各回fresh入力権限を分ける限定修正を点検する。製品sourceは進行中compileの終了まで不変更。

- `remote-delegate-positive-v3`: exit101/827.173秒、log `2632dd28c90040e4d1a74d34c1540e399f8397b7f7f757595404ffff18e322b7`。通常test build13分33秒、2件失敗。保存通常test binary `bin/server-tests-remote-delegate-positive-v3` SHA `09797896d3dc1dd215ab390e2521a9bdfa97d760eb2eab4b51d2afa2a5c1d5fa`。realm側はreceive閉鎖、recipient側はdelegate_sample source=true/Unknown,falseの10秒timeout。
- `remote-delegate-failure-isolate-v3`: 同保存binary/別隔離stateでexit101/20.269秒、log `e9346bc63813da14241886d5fdb72720d99a50ca6812f2954b85c8242e61d513`。両方ともdelegate_sampleのUnknown,falseで10秒timeoutを確認、realm/cleanup対象assert未到達。
- rootがLiveConfig.default(132x43)、Screen.capture_observationの末尾24行、strict blocker4行を一次照合。共用full fixtureの質問文が1-based19行目で観測範囲20〜43行の外にある。composer22/23行は入るのでIdle→full後Unknownと整合する。製品の観測上限・検出条件は変えず、新fullフラグだけ20〜23行へ描く最小試験修正を準備。実default寸法の通常binaryで確認してから追加test buildを判断する。
- 期限の限定3file修正はソース固定解除後に適用し、scoped rustfmt/diff検査成功。D110所有対象は33paths。`remote-delegate-expiry-v1` の型検査が成功し、通常soda buildへ進んだ。試験fixture行位置の修正はこのbuild終了まで未適用。

- `remote-delegate-screen-rows-v1`: 保存00cf通常serverでWS resizeなし/同じbash set-m・codex実PTYに元asset/私有修正版assetを使い、HTTP実観測の分類だけ比較。exit0/1.613秒、log `ff9ecdf0e5dd1b195dcd02478c9c9219b0f197847b3ab15231ad6fe0ba548671`。生出力:
  ```text
  original_row_19: idle -> none
  patched_row_20: idle -> screen_blocked
  ```
  この診断はgraph round/realm終了/Hub row cleanupの受入を代替しない。新fullフラグの描画位置だけの修正根拠とし、現通常build終了後に適用する。

D110 遅延返答修正の通常候補:
- `remote-delegate-expiry-v1`: exit0/611.218秒、log `964091b853313ac38ac85b7a4a30cd30eb4ec1762feaa686b4a837c05a5e5519`。server lib/libtest型検査と通常soda build成功。保存 `bin/soda-remote-delegate-positive-v4` SHA `8c2ff8114a7611b74d0902a47a7dcd618663de010a9022223db40b84c3dba56d`。診断出力のない通常binary。
- build後、新full fixtureだけ20〜23行へ描く最小修正を適用。旧show_blockerの既定19とoverlayのbytesは不変。Python AST/diff検査成功。
- `remote-delegate-expiry-tests-check-v1`: exit0/83.553秒、log `408ae0f23ac1ec3cedea157a9758d6438b38cbf47fe3269e01812c46d90130df`。新fixtureと期限修正のserver lib/libtest型検査成功。
- `remote-delegate-final-gui-v1`: 通常v4と不変delegate snapshotでexit1/88.121秒、log `8de6f03b2110473f48a8764ad31b4fbf1bb258860ea1bb1a62b19002a3d0794c`。B1→CはCommit後6.2秒待機から一回approve/CR成功（修正前v11と同じ拒否を解消）、同BのB2→B1 cancel/ESC、A1→B2 approve/CRも一回成功/duplicate拒否/他pane不変/used1/historyまで成功。最後B1→A1のフォーム保存が拒否され、4経路全体の終了は失敗。
- rootが既存client-core graph/validate.tsとLinkPanel.saveを一次照合。承認は同じsourceの相手が1つまでなので、B1→Cを残したままB1→A1を足すfixture自身が既存規則に違反する。validationを変更せず、未使用source C→A1へ置き換えて同じremote→localを確認する。先のv10の粗いdelegate失敗とも整合する。新候補はprivate準備中。
- 修正済みdefault画面の分類実証と型検査後、pendingのrealm終了/recipient cleanup2件だけを `remote-delegate-positive-v4` で開始。sourceを再び固定し、同通常v4でsource変更後の非入力GUIも実行する。

- `remote-delegate-gui-v12-source-change`: 通常v4でexit0/35.694秒、log `162ea8bd08b8d03b4113550c267595c1311e21ad5c5c4a87f8d1038878f33c1d`。B2→Cのexact full notice/Commit/browser sent後にsourceを実Idleへ変更し、一回CLI拒否/空stdout・全paneの追加入力0・A used/sent1とprefixだけの履歴・B/C graph空・正常cleanupが成功。rootがPASS graph画像も確認した。source画面変化を無視して返信する修正ではない。
- private v13の4件目はC→A1へ変更し、機器Cのprefixを元のラベル規則で期待する。v12→v13差分をrootが全文読解し、fixture.py bytes同一/Node構文成功。既存のone-supervisor検証を保った4経路と6.2秒待機を通常v4で確認中。

- `remote-delegate-gui-v13-full`: 通常v4/不変delegate snapshot、exit0/78.689秒、log `0ea07a666d2bd534d26502ba81896fe486077c337f94a85363a94171ea31967d`。B1→C approve（Commit後6.2秒待機）、同BのB2→B1 cancel、A1→B2 approve、C→A1 cancelの連続4経路でexact notice・CR/ESC各1byte・duplicate拒否・他pane不変・browser4sent/各used1/元prefixだけのhistory・B/C graph空が成功。one-supervisorの既存規則を保ちsourceを重複しないfixtureとした。rootが最終graph画像を確認、JSエラーなし・通常cleanup成功。候補snapshotは正式Rust埋込配布とは区別する。source変更後0byteは直前の独立source-change候補で成功済み。

T4 Codex完了から自動要約の追加代表:
- rootが固定TSのSummaryService.ts99–143とcomposeServer.ts783–793（working→idle/source/config/枠/debounce）、既存AgentToolsSettings/ConversationWindowの自動更新導線を一次照合。Rust Hub.auto_tickのrun/report世代/settings/元workspace照合と既存Codex物理完了試験・Source summary読取形式を確認し、新しい実装を追加せず既存経路の結合代表を用意した。
- private fixtureは成功済みClaude自動要約GUIからCodex入力元だけを派生。識別用Python模擬Codexの実PTY子が実sodactl report-hook（SessionStart/同turn Submitted/Stop）をpane.sockへ送り、自然なworking/idle画面と私有Codex rolloutを使う。要約モデルは隔離した既存Claude制御fixture。実Codex provider/モデルの受入とはしない。
- `codex-auto-summary-browser-v1`: 保存通常v4と不変delegate snapshot、exit0/42.663秒、log `12d82c4594e7cbc45ff7f19ad1592d309865aed50e606ecfbc8c0ab936b13234`。既存Settingsで自動更新を有効にし、全browser contextを閉じてから同turn完了→要約runner1回、資料marker入りpromptを確認。重複Stopで追加起動0、再接続後に既存会話要約画面のcache「要約結果 1」をDOM確認。JSエラー0・通常終了/子reap成功。新規製品変更・全Claude行列の再実行はなし。これで以前未了だったCodex入力元の一代表を補うが、他provider/remote/要約実行モデル全体やT4正式点検を受入済みにしない。

T4グラフ窓の遅延フレーム代表（継続中）:
- rootが原典GraphTerminalController全文とGraphTerminalLayer/TerminalHost、採用native-mainの画面切替closeAllとnative-connection.setGraphView/resize権限を一次照合。A窓を開くとAのtabを選ぶ既存制御を保ち、baseへ切替後はB tabを明示選択して実begin/ACKを待つ。自動でBへ戻す新仕様を追加しない。
- `graph-terminal-hidden-browser-v1`: 通常v4/不変snapshot、exit1/15.571秒、log `7af4d6b76694faeb0f3f9162a5e115cc74bbcc996c143ad917f0bd3ac1ee5cbc`。実A端末フレームを中継で保留し、base/B明示選択→B実begin/ACKまでは成功。保留解放後の粗いrelease-and-verify段階で失敗し、正確なassertが診断にないため製品不具合とは未確定。新private診断で各assertと安全なfocus/current/input/resize/outputの真偽だけ採る。元の代表はBのcurrent ACK後を対象とし、base A→B切替途中の受理済み操作と混同しない。既存フレームを偽造せず、hidden/遅延が成功したとは記録しない。

D110 接続終了2件の最終通常test確認:
- `remote-delegate-positive-v4`: exit101/819.557秒、log `66c7c313bb72f27713163492ee8eba8b07ac7b950fa7c7da7f0aa9e55bd300d9`。通常test build13分31秒。source realm終了は成功、recipient側はreceiveのmachine stream closedで失敗。保存通常test binary `bin/server-tests-remote-delegate-positive-v4` SHA `f16f7006325ddd51d57b9e846260c3c63de473165d504aef2cc9c33d9ad45317`。
- `remote-delegate-failure-isolate-v4`: 同保存binary/別隔離state・バックトレース指定でrecipient1件を実行、exit0/9.79秒、log `3a5093ee2ba88d4faa350987ed8401ca6ac34a8152dde34736a4d244efac38c2`。ソース変更・再compileなしで成功。
- `remote-delegate-lifecycle-confirm-v1`: 同保存binary/新隔離stateで2件を続けて確認、exit0/13.795秒、log `1b7356bc1bff3b1b042c4d045745a0fadbf468beff7f720af2e6a37b6ae0cfca`。Armed後realm closeでstreamを保持したままserver終了、retired後新realm Catalog成功。recipient Commit後のstream切断でexact Hub row不在を待ち、同じキーの次のDeliver/Commitを一回実行し、両回のrow退役とCatalogを確認した。初回のreceive閉鎖は非再現だが原因未確定とし、負荷原因や一般的な安定性を証明したとは扱わない。
- 33所有pathのRust scoped rustfmt --check、差分空白検査、aidev verify --strict、coverage13/13とprogress --checkが成功。正式T4全体taskcheck/cross/fresh final/通常埋込配布・別worktree smokeは未了。両実登録順の衝突/通信枠飽和/受理入力中停止の未検証を維持し、今回を限定チェックポイントとして扱う。

- `graph-terminal-hidden-browser-v2`: exit1/15.48秒、log `840a291dd7c8fa68b62b6305be62ac8de24e53e8c21144792d5d6b0f463d6eae`。新B begin/ACK後に旧Aだけを解放するとB current/focusがなくなり、入力/resize0・pageerror0。rootがClientのordered consumer、unknown entry拒否とunsubscribe ACK後のentry削除を直読。fixtureが同一WebSocketでAだけ保留し、後続unsubscribe ACK/B beginを先行させていたため、実通信では不可能な順序を作る。検査を緩めずFIFOを保った試験に修正する。
- `graph-terminal-hidden-browser-v3`: FIFO保留版はexit1/21.982秒、log `556fa2ce3df3356ba3c395017c5026474c303a97638d39e5e13061415afba7bc`。保留中のA unsubscribe送信待ちで失敗。先行input/control返答も保留するため、後続controlの送信を解放前条件にするfixtureは循環待ちを作る。Bの実DOM選択とA窓退役の後にFIFOを解放し、その後新B begin/ACKを観測する代表へ訂正中。どちらもhidden/遅延の受入には数えない。

- `graph-terminal-hidden-browser-v4`: FIFOと循環待ちだけを修正した通常v4/不変snapshot、exit0/15.404秒、log `e5ceed94e93d21cf708abf2b69ec3b430b0c84e45ac3fd66647d20abdb1f5312`。実旧A terminal rows/commitを含む受信を順序どおり保留し、A窓退役→B tab/DOMの明示選択後に一度解放。新B begin/同run-sequence ACK、保持したfocus/current、分割printfによる独立した完全出力とB input、B ACK後A input/HTTP resize0、pageerror0/正常cleanupを確認。rootがprivate v1全体とv2–v5差分を読解・Node構文成功後に実行。旧Aだけの順序入替は不正protocol、保留返信前の後続control待ちはfixture自身の循環待ちで、製品変更は不要だった。document.visibility変更/実別物理接続/全interleavingの証拠とはしない。

D111 テキストclipboardの限定検証（継続中）:
- `desktop-clipboard-short-v1`: exit0/144.965秒、log `b3ae2665f02cdcebdf951d1bca6b80d0b7292e9cba3eee5a4a504c9638d3b60d`。protocol desktop_view、native desktop port、Client native desktop settings、candidate vue-tsc、server lib/libtest型検査が成功。
- 既存Worker enqueueと既存AgentHttpFixture/SourceGateを使う最小試験を追加。enable→writeの同一FIFOとwire、off→on→offで最後のoff保持・旧pending失効を確認する。実stdin poll/raceの結合実証ではない。`desktop-clipboard-worker-check-v1`: exit0/68.715秒、log `320e8e68a4aab480b49343f9fc650dfe0a135b6b9b3ded2a133f0f66ea76bedc`、追加後型検査成功。独立Terra mediumによるD111限定静的点検で追加指摘0（正式T6全体taskcheckとは別）。
- `desktop-clipboard-portal-v1`: exit0/0.296秒、log `35768e73ceb6e44f2a2e6b613f7c35c4c49df96aff754200004bd39c06b36bc2`。原典Clipboardクラスの既存9試験を現在の固定helperへ向けて成功。D-Busはfixture、実owned pipeを使い、取消・OS/human grant・UTF8/上限・write入力許可を確認。実OS Portal/画面/クリップボードサービスに接続した証拠ではない。
- `desktop-clipboard-vue-v1`: candidate build成功/不変snapshot `next-native-remote/clipboard-candidate-dist-v1`、entry `index-Bkml4mNA.js`。GUIはexit1/34.966秒、log `5153410a6b65291bd42200c075305aab22d7bbe0561b271cab5fe446fde425c2`、setupで失敗。段階診断を足した `desktop-clipboard-vue-v2` はexit1/32.512秒、log `38cc0b251c2abf3b4261bb79fbb413d87ea3f8c946ee50c44c1f67f0324b082d`。login_app_shell timeout、pageerror0、ログイン入力1/app-shell0。保存通常D110 binaryは旧2boolean設定応答、新candidateは現3booleanを厳密要求するため、同一候補serverのbuild後に再確認する。clipboard画面や操作の成功とは数えない。
- 通常server対象desktop_share試験と通常soda buildを一度に開始。完了まで製品ソースを固定する。実Portal/OS、他OS、rich/file/audio/agent能力は今回未受入。

- 初期GUI診断の補足: rootが成功済みcheck-desktop-v5を直接比較し、今回driverにChromium local-network-access許可が欠けていることを発見。native-mainのdesktop設定GETはcatchされるため、旧2boolean応答だけでログイン停止の原因と断定しない。private driverへ既存成功例と同じ許可を追加し、現serverとの一致候補で再確認する。製品修正や検査条件緩和は行わない。

- `desktop-clipboard-login-v1`: 同じ保存D110通常binary/同じcandidateで、成功済みfixtureと同じlocal-network-accessだけを補い、ログイン〜app-shellに限定してexit0/17.923秒、log `fa373a850a995cc1a6073cc43bdba38305542a09ffbd38869cb5a8d6dded6964`。ブラウザPOST login200/app-shell表示/pageerror0/正常cleanup。初期失敗を製品不具合とせず、現3boolean serverの後にclipboard操作本体を確認する。

- `desktop-clipboard-runtime-v1` の対象server libtestはbuild11分28秒後、desktop_share 20件が成功（実行0.23秒、0失敗）。保存 `next-native-remote/bin/server-tests-desktop-clipboard-v1` SHA `a4b95d13a232f343ece81d3f27b94acec69272a0a9f85abeb9eccfb9d1f675bd`。Session read/write許可/旧操作退役/単一期限境界、helper strict結果/許可、専用budget/partial poison、JPEG/worker出力機会とenqueue順序を確認。runは通常soda buildへ継続中のため全run receiptは未確定。
- `desktop-clipboard-bridge-v1`: 同じ新libtest、exit0/1.018秒、log `3faa3eee694de8fb3e84903883149cb5f0fc0d85ed2406e6aebff053ab622b90`。desktop/desktop_controller6件と実mux queued-byte退役1件が成功。実CAS/外部不正設定/失効後partial不明・release追記禁止/HTTP observer取消後lease保持/失効sourceの実mux送信禁止を確認。未変更の中継全体を再試験しない。

- `desktop-clipboard-runtime-v1` 全体: exit0/1136.276秒、log `d0db7d9183c5bb5ce218f6a9884c3a3218d5e7d6420b9411a5fe7dac2c42ecb7`。20件のlibtestと通常soda buildが成功。通常保存binary `next-native-remote/bin/soda-desktop-clipboard-v1` SHA `d9a19d03b2b62f0c2712de34ddd0c754905d7f9bb1dde60a0785da18eda47061`。source固定を解除。通常binaryは既存11WIPを含む作業tree由来で、この変更のcommit対象には含めず、正式配布・別worktree smokeの代替としない。

- `desktop-clipboard-vue-v3`: 新通常binary/不変candidate、exit1/22.634秒、log `01b19f732e4ad18f2427b8a235533d390ca52b0b864a8c4390e89def5ef5ad85`。login/直接GET3boolean成功後、粗いsettings_defaultsでtimeout。チェック項目別の追加診断へ進む。
- `desktop-clipboard-vue-v4`: 同binary/bundle、exit1/48.359秒、log `a73cfce67c367463d2e3bd62a0dda5b330c932ad6203057a239b0ede8cd65aa8`。設定の3false/3true実保存/readback/stale409/設定不変/別B不変を通過、既存desktop窓のclipboard detailsがattachedの後、非表示のsummary clickでtimeout。rootがVue1247/1274を直読し、既存「情報・設定」ボタンを押してcontrolsを開く手順がdriverから欠けていると確認。製品UIを替えずdriverの操作順を修正。malformed result後も既存stopはready=falseでclipboard自体を取り除くため、存在しないtextareaのdisabled判定をsocket閉鎖とpanel消失へ正す。初回settings timeoutはこの実行では再現せず、原因未確定として正式点検へ残す。

- `desktop-clipboard-vue-v5`: exit1/23.633秒、log `c7428eaa353c01fd9779f457c5ade8f35abb300d23bf14d36db5380457e4ab1d`。情報パネルを開いてon/off/onまで進むが粗いgrant_fifoでtimeout。rootが失敗画像を確認（解除ラベル・無効textarea）。`desktop-clipboard-vue-v6`: exit1/23.607秒、log `4409f639de807006ede8e28692b892336c7d421f303a06d0b43e327232b63b81`、段階診断で最初の応答の受信計数が0、送信は[true,false,true]。rootがインストール済みPlaywrightの実装を直読し、routingがdocument初期化時にWebSocketMockを後付けするため、先に付けたnative observerもmock受信を観測していないと確認。製品や順序判定を替えず、pageロード後・desktop生成前に透明なconstructor Proxyとmessage listenerを付ける。send/close/アプリhandlerは変更しない。
- `desktop-clipboard-vue-v7`: 同じ通常binary/不変bundle、exit0/20.898秒、log `10da95acd03754521db6c1547bba5bc3a74de401546f373418714123f8495a99`。実設定の3false→既存Vueで3true保存・revision読戻し・stale null revision409/値不変・B設定不変、既存「情報・設定」からclipboard、on/off/on送信順、ブラウザ自身が受け取った各状態応答と旧2応答で無効/最後の応答で有効、同期開始待ちの停止→再開始/古いread無転送、read成功のtext欠落/write成功のtext過剰後にsocket閉鎖と操作panel消失、pageerror0/通常cleanupが成功。rootが成功画像を確認した。desktop WS応答とnavigator.clipboardは制御fixtureで、実OSの取得/貼付/画素/Portal許可の証拠ではない。off enqueue failure、内部waiter promiseのsettlementをこのUIだけで実証したとはしない（不正結果の検査前にwaiterを保持する修正は静的点検）。初回設定timeoutは後続4回で非再現だが原因未確定のまま残す。

D111 pending許可表示の回帰負対照:
- 修正したRemoteDesktopWindowの`clipWanted` ref化だけを修正前のplain letへ戻し、別candidateをbuild。`desktop-clipboard-pending-build-v1`: exit0/4.512秒、log `6b212458d095d326e1e8ef36f64453c7b4e867f8425d0e2973baba62e2c0511f`。負対照entry `index-9kO1F9g5.js`。try/finallyでソースbytes/modeを復元（SHA `55cafbb7d0ee17e7110bc7c0e47542f2314e4136594b8530d956576883e7485d`, mode0644）し、正例も再buildして元のindex.html/entry `index-Bkml4mNA.js`と一致。Rustは再buildしない。
- `desktop-clipboard-pending-negative-v1`: 同通常binary/負対照bundle、exit1/20.362秒、log `9ce595dd1c88fcd571f63da3fea4e7b490e724565087043a1bbef9eed778ebc0`。設定の保存まで成功、grant true送信1件、応答0件の待機中に対象assertで失敗。rootが失敗画像を確認し「許可」ラベルのままを確認した。生出力:
  ```text
  Error: clipboard UI fixture failed: pending_grant_revoke_button (Error, timeout)
      at file:///workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/next-native-remote/clipboard-gui-v9/check-pending-grant.mjs:76:427
  ```
- `desktop-clipboard-pending-positive-v1`: 同じ短縮driver/通常binaryと元の正例bundle、exit0/18.406秒、log `e202f98a86102c919ee3acaedb009c487805a446cbdc4e04f49fb1effbbf6a94`。応答待ちのまま「解除」表示へ変わることを確認。全ガードの変異試験は追加しない。
- D111は20paths（製品/試験19、利用手順1）と工程記録の限定checkpoint。T6全体taskcheck・実OS Portal、正式配布/別worktree smoke・全画像比較/cross/fresh final、T4のprovider残差は未了。受入率82.7%/完全受入67.2%は据置き。


## D112: AGYの既存設定・会話・数値・履歴の接続（検証中）

対象HEADはD111の`2b8aa1d2`上のD112差分。既存VueのSettings・会話窓・PaneInfo/Dashboard・PastSessionsと、現在の認証済みpane報告、固定の記録パス、既存pool/owner/CAS/固定argvを使用する。原典照合はroot、実装案と内部点検はTerra medium、上流案はSol medium。単体の成功を実AGYベンダー/モデル実行や全体受入としない。

- `agy-short-v1`: exit2/132.818秒、log `b1e78cadc04d472ebeba753e73446e61475d928974d501b228c6b5f94954e269`。protocol2、数値/body/history/cache/record再検査5、resume argv1、Web6files38件は成功。Vue型検査はNativeFactsの種類集合にAGYが欠けて失敗し、現在報告の型を追加した。
- `agy-metadata-v1`: exit101/82.302秒、log `e327d51ce4670247c73e9e890a6c9efd833c6d2ce3d46ab910cdb84a30a0b72f`。新しい設定変更関数の可視性不足1件を修正。
- `agy-metadata-v2`: exit0/97.002秒、log `6c5ec83d6920f1aa97f457224da554ea59bfd3180ff76fe6dddd5854665ad9b0`。server/CLIの`--tests`と採用Vue型検査が成功。
- `agy-web-v1`: exit0/5.436秒、log `03fd3bb62aae14c5734743dd3b1dc267df0593c193ee77424a14da4ed680bbce`。既存native連携clientの対象1件と候補Vite buildが成功。
- `agy-protocol-target-v1`: exit0/0.041秒、log `70badadc1284c134b040eb9fe63444e43dbd3996d6b7d8b0030176753b648c97`。short-v1の保存済み同protocol試験binaryで、厳密な4種類statusとAGY限定mutationの2件を確認。後のprotocol差分はunused mut除去/整形のみの時点で実行。
- `agy-runtime-v1`: exit254/204.572秒、log `ff16c6db40ebc8ea7913c350cd0f759827036dd75f941c61868ea3550f055b93`。AGY報告が既存の3種限定graph decoderへ届く漏れをrootが発見し、試験開始前に所有cargoを中断した。新しい通常binary/実行試験の成功記録ではない。cargo/rustc終了を確認後に修正。
- `agy-graph-check-v1`: exit0/158.673秒、log `ec1949df39bb40ed3f7da14ad73c6369c0c84c31fbb3581aaaff9f1b56a2f1e2`。protocol graph5件、server/CLI `--tests`、Web observation14件、Vue型検査、候補Vite buildが成功。AGYを含むgraph全体を拒否しないことと、AGYの子数を許可しないことを確認。候補の不変snapshotは`.git/aidev-notification-fixtures/next-t4-agy/candidate-dist-v2`、entryは`index-CBE88s_R.js`。

独立点検の反映: 購読中だけのAGY前面失効確認、Hub再読時の世代退役/未報告購読への復帰、Webノートrenameの最終前面検査、自己paneノートの保持済み証明でも最終前面検査、graph単独読取の古いAGY抑止、TUIの予約一覧でAGY行を受理し対応対象はClaude/Codexのまま、固定子dir操作での設定準備を追加。新規で未公開の接続を検証しており、全ガードの変異試験は一律追加しない。最終実PTY/保存操作・CLI/TUI試験・GUIは後記する。

- `agy-final-metadata-v1`: exit0/86.217秒、log `41b400098727701d117d1b0a160cc6f87953b2151da46f8105671fea68d6de41`。自己pane証明・graph表示・TUI予約・CLI fixture/helpを含むserver/CLI/TUIの`--tests`が成功。
- `agy-runtime-v2`のserver libtestフェーズ: release build 11分39秒後、AGY対象6件が1.28秒で成功。実copied AGY foregroundからA→B、通常テストpeerの偽AGY拒否と前報告保持、終了後の保持済み自己pane証明の拒否（Hub再読前）、graphのAGY非表示、source changedとsource:nullへの再購読を確認。設定は無関係項目保持/繰返し/無効化保持/不明項目拒否/実中間symlinkで外側dirを作らない/未導入解除でdirを作らない。保存した同test binaryは`next-t4-agy/bin/server-tests-agy-v1`、SHA `a4ff4ff4add78e5c72684f4bd8a575b799403c4663b2a2c2350136c25f19c917`。バッチは通常server/CLI/TUI buildを続行中。
- `agy-common-lifecycle-v1`: exit101/3.668秒、log `b70d215dece682faa66c6ebe656c3b75f527684e19c626e6d35bbf9f5e9a5061`。同binaryの共通session_tools_transportは5件中4件成功。1件はCopilotに対する古い`source:null`期待値で失敗。
- `agy-common-baseline-v1`: D111保存済みtest binary（前節のSHA `a4b95d13...`）の同じ1件でもexit101/0.296秒、log `007b4db6e7844db5216016109657a7c22d3c0f12bc62b030f0be4e7dabf9a292`。同一assertで同じ実値だったためD112退行ではない。生出力の該当部:
  ```text
  assertion `left == right` failed
    left: Object {"kind": String("copilot"), "session_id": String("f273b50f-f048-4947-81e0-68c86d4f239d")}
   right: Null
  ```
  原因は既存試験91行の`Copilot is not a Core source`という古い期待値。現在のsource watchは既にCopilotを表示する。試験期待値の更新と実行は次の同T4バッチにまとめ、D112でサーバー全体を再compileする理由にしない。既存失敗を全件成功とは記録しない。
- `agy-core-watch-v1`: 同じD112 test binaryで既存Coreの会話購読の共存・再登録・解除の1件がexit0/0.698秒、log `e9f112ed5f6a9f3c894a65321c228353ff33d539e5fc25ccf5958b86c2ff1698`。上のバッチは最初の失敗で止まったため、この1件は別途実行した。

- `agy-runtime-v2`全バッチ: exit0/1455.658秒、log `6373800c3e44274b55d3e5c06fe121b4505ddee4f04c146cc4dc72c6d7398812`。上記server6件に加え、通常server build、CLI hook7件、通常CLI build、CLI AGY2件（hookの再確認とgraph decoder）、CLI integrations2件、TUI AGY行を含む予約一覧1件が成功。同じ候補の通常serverは`next-t4-agy/bin/soda-agy-v1` SHA `c2942c63a6723244d9c11f809677360f2b50798525f9cc045f5618f0d5f6a34d`、CLIは`bin/sodactl-agy-v1` SHA `7d27dd856d238dc8ccfee035c534f45b9e793adacbda3007f851bfa30829f11e`。既存release target/jobs2を再利用し、debug/新target/検証専用flagsは追加していない。
- `agy-gui-v1`: 上記の通常server/CLIと不変candidate-dist-v2でexit0/15.716秒、log `b8a161fc7a82806396696b676024f806e776cac560fdb73108f7ef29cd1da9d8`。隔離HOME/state/loopbackで既存SettingsのAGY導入→実設定の固定entry1件と無関係JSON保持→実paneのcopied Python executable名agyが実際に導入されたコマンドを実CLIで起動→既存会話窓の利用者/応答DOM→PaneInfoの150（入力100/出力20/cache30、価格とcontext未取得）→既存履歴のAGY選択/検索行→解除/無関係JSON保持、pageerror0とowned cleanupが成功。GUIの合否はブラウザDOM/受信・送信フレームに基づき、独自クライアントの受信を表示確認の代用にしていない。rootが`/tmp/soda-workspace-organization-agy-gui-v1-s674a49y/tmp/soda-agy-gui-isBJ0q/usage.png`を確認。実AGY提供元のモデル呼出しや実アカウントは使っていない。履歴の実resumeはこのGUIでは実行せず、同FD/記録の再照合と固定argvの対象試験で確認した範囲を保つ。
- D112は既存画面の限定接続checkpoint。T4全provider/全能力、T6実OS/全体taskcheck、T7配布切替・別worktree smoke・全画像比較/cross/fresh finalは未了。既知の旧Copilot試験期待値も次T4バッチに残す。受入率82.7%/完全67.2%は据置き。

- fresh Terra mediumの独立contextによるD112限定checkpointレビューは追加指摘0（`next-t4-agy/final-review-v1.md`）。T4全体taskcheck、cross、work最終reviewの承認に代用しない。strict/coverage13/13/progress/diff/scoped rustfmt確認済み。


### D113 Muse 限定接続（実装・検証継続中）
- 対象HEAD ce8ee70a 上の所有差分。既存Vueの設定・会話・履歴・利用状況へ接続中で、正式T4の受入/進捗加点は未了。元11の無関係WIPは除外。
- `muse-vendor-probe-v1`: インストール済みMuse 1.4.25-R9361.1を私有HOME/XDG/PTYのecho providerで起動。SessionStart/source startup、4つのSODA変数消去、同session/tty・別pgrpのshellからのフックを実測。exit0、1.755s、log SHA256 88b6fb5c9bf84f71b9a9111583c007ba3cb18c3063c7c81560081119def87947。通常の同pgrp限定案をMuse専用祖先確認へ変更する根拠。実server/モデルの受入証拠にはしない。
- 同じ私有vendorのsession.jsonlをrootが直読し、ユーザー・確定応答・reported provider usageの実shapeを照合。履歴cwdはruntime.session.metadataのrecord.workspace_rootであり、一般cwdを読む案を訂正。旧形式のfallbackは追加しない。
- `muse-short-v1`: release/lockedのprotocol3件、agent-usage5件、tasks1件とWeb296件、Vue型検査PASS。exit0、144.230s、log SHA256 8f4326433142674ca1d996bb7247edbf5ccf279cc0db3c0129d418b383873efa。後続の祖先・履歴修正は別途再検証中。
- Terra独立checkpoint静的点検internal-review-v1、祖先/履歴/共通実PTYテスト追加後のfix-review-v1は指摘0。正式taskcheck/cross/fresh finalとは別。
- `muse-metadata-v1`: 別pgrp/異なるprovider/別session/内側非leaderを実PTYで確認する1件と履歴修正後のagent-usage6件、server/CLI/TUIの--tests型検査PASS。exit0、160.314s、log SHA256 808c93bced2bba33a1c619ccdb7b9e2e6eda9185aeb9f9b1fb3c4a64d14cfafd。
- `muse-web-v1`: Vite配布候補buildと私有immutable assets保存PASS。exit0、3.051s、log SHA256 b8b69d051661cd071468b5124fb4493dc24917f3ed39ced480153a06150d0fe5。entry index-tjHRt2nX.js。実server/CLIとのGUIは新しい通常binaryの完成後に実施する。
- `muse-runtime-v1`: release/locked・jobs2でserver Muse4件（固定設定3件＋実PTYの前面・A→B・偽peer拒否・終了失効・保持中self-pane proofとgraph/source watch退役）、同一保存binaryで共通Tools5件とAGY1件PASS。通常server/CLI build、CLI hook8件、Muse graph射影1件、integration CLI2件PASS。Muse名の後段filterはhook1件を重複実行しており、unique合計へ重ねて数えない。exit0、1352.685s、log SHA256 b7e9a08f27ec9c01bea8c927878642bf395c0691e532837649594b448eae7f36。Copilotの旧null期待は現行source値へ訂正し、この同じbinaryの共通5件で成功。D112の修正前/D111 baseline両FAILは前節に保存済み。
- immutable成果物（いずれも`.git/aidev-notification-fixtures/next-t4-muse/bin/`）: `server-tests-muse-v1` SHA256 0c5828cd77cc4ab0ef39151bfede506380d158a4f34fa5582b9b88c0b13fd508、`soda-muse-v1` SHA256 7eedf091d9f8ee8e455ec3a631a4776f98903e8bc3bde0703a386d9e05ebe664、`sodactl-muse-v1` SHA256 a117e69b54869827b46a6cae6fbd79fb05d1b49b3c3e830f86f33331f188e600。通常候補assetsは上記candidate-dist-v1。
- `muse-gui-v1`（私有driver gui-v2/check-muse.mjs）: 実通常server/CLI・認証socket・PTY・採用Vueで、既存設定からMuse導入→全4環境を消し別pgrpでnative hook→現在のuser/assistant本文→PaneInfoの入力70/出力20/cache30/合計120と料金/文脈の欠測→履歴の種類/検索/metadata cwd→初回actor終了→既存『別ペインで再開』一回→新pane/runと正確な`muse resume UUID`・cwdの単一実起動記録/DOM選択/current ACK→解除/他設定保持/JSエラー0/cleanup、PASS。exit0、19.792s、log SHA256 bce645b755d8afbec7a1842acbeca5eb74ccad57e991d44ae9d17a1fe78e3709。rootは`/tmp/soda-workspace-organization-muse-gui-v1-c8_h1pbr/tmp/soda-muse-gui-REuawz/usage.png`とresult/resume-logを閲覧。
- GUIはコピーしたPythonをMuseとして使う制御actor/fixture記録。実vendor/modelの会話・再開の成功とは主張しない。実vendor echoによるフック方式の確認とは証拠を分ける。新UI/旧設定readerは追加せず、正式T4/taskcheck・T6/T7・通常埋込配布/別worktree smoke/cross/fresh final・main mergeは未了。
- `muse-environment-v1`: PTYの固定4項目parserの欠落/重複/空/非UTF8/末尾欠落/不正field/64KiB超拒否の対象1件PASS。exit0、9.124s、log SHA256 d758c2595337de6470751124b0e532dfc1b7f9672499a3f961a26f25edb12397。fresh checkpoint final-review-v1は指摘0、後続runtime/GUI結果の限定範囲も記録。


### D114 AGY/Muse ToDoと共通手動要約（検証継続中）
- 対象HEAD91d9ae27上の所有差分。固定TS AgentTodos/UsageWorkContextをroot一次照合し、既存Source::todosと分析用report_excerptのselected session/現行snapshotを接続。手動要約の入力は既存messages経路であり、分析用ToDo抜粋とは別。
- 独立checkpointで同IDの後続不正行が古い値を残す点を1件検出。`provider-tools-negative-v1`は修正前の新helperと回帰試験で実行し、狙った2件FAIL（同時に4件PASS）、exit101、28.083s、log SHA256 0250ae0c0dc9848450874c16bdbe23ee4d18e45e3a23b7655b990da65c5f29ff。元の有効項目を復活させないため、同じID正規化で最後のraw rowを選び、不正な置換でも旧値を落とす。修正差分の独立再点検は追加指摘0。

```text
---- source::report_excerpt::tests::analysis_excerpt_drops_invalid_last_duplicate_for_each_provider stdout ----
assertion `left == right` failed
  left: 2
 right: 1
---- source::todos::tests::provider_duplicate_invalid_latest_does_not_restore_prior_value stdout ----
assertion `left == right` failed
  left: 2
 right: 1
test result: FAILED. 4 passed; 2 failed; 0 ignored; 0 measured; 181 filtered out
```
- `provider-tools-short-v1`: 修正適用後、ToDo11件＋分析excerpt6件PASS（負対照の2件も同じ対象内で成功）。exit0、30.354s、log SHA256 8208f4b8b28c73e4f0e6f71a3b99e79ead828e3b4291a26b98eda380dd1ddbba。保存test binary `next-t4-provider-tools/bin/agent-usage-tests-tools-v1` SHA256 c696b9f923c71809081afe50cbfa246586e058146507892c465e62a308b97482。
- `provider-tools-web-v1`: Vue型検査＋Vite候補build/immutable assets保存PASS。exit0、14.240s、log SHA256 61e0ab8a9f0b1ef7439152c6b23e05f4bb92e4c3800d4903c86e1284b60d514c。entry index-BUWUmnM-.js。SessionToolsWindowは既存loadのreason→日本語表だけを追加。
- fresh checkpointでの明示ID/位置IDのnamespace分離提案は、原典の同じString ID/Map後勝ち規則をroot一次照合し、仕様裁定として非採用・解決。追加の未解決実害はなし。正式T4/taskcheck/cross/finalを代用しない。通常serverとGUIは後続で確認する。
- `provider-tools-runtime-v1`: 変更するagent-usageの対象試験後に通常serverだけをrelease/locked buildし、immutable `next-t4-provider-tools/bin/soda-tools-v1` を保存。exit0、363.184s、log SHA256 06e0f14ec845b36748024fd593f00ebabbb6d7d5c660eeb3210ffb2c87e9011f、binary SHA256 f6386f1a27fbbf571b3dd504a4a8ab061c7393516bd394f33e0ca2b8d8fb3e04。未変更のCLIはD113の保存binaryを使い、server全lib/TUIは再buildしない。
- `provider-tools-gui-v1`（私有driver gui-v3/check-tools.mjs）: 新通常server/immutable候補Vue・D113CLIで、既存Muse設定→認証済み制御actor→同じ会話のToDo明示空/完了項目/foreign stream無視/正規空/snapshot不在のunsupportedと日本語表示・0/0非表示を、各追記後の実再読込RPC/応答とDOMで確認。既存fake Claude runnerによる手動要約のuser/assistant入力・結果保存・窓再表示時のcache/追加生成0→同actorの別UUID報告→旧結果退役→新sourceだけの生成2回目、設定解除/他設定保持/JS0/cleanupもPASS。exit0、18.792s、log SHA256 76d9dcf4427de5016a103384db7fc0f190c5cfb63f8cb977f19caca5cc75262d。rootは`/tmp/soda-workspace-organization-provider-tools-gui-v1-235dnynq/tmp/soda-muse-gui-SxYGHq/{todos,unsupported,summary}.png`の3枚とresult.jsonを閲覧。
- GUIは制御Python actorとfake summary CLIによる実Rust/実Vueの確認で、実vendor/modelの成功ではない。AGY branchは対象domain/file/分析抜粋試験、共有UIはMuse代表で確認。要約入力・cache・source退役は共通実装が動き、新規の要約実装は追加しなかった。正式T4/taskcheck・T6/T7・全体配布/smoke/cross/fresh finalの受入は未了。

### D115 子の公表本文・個別数値・正式履歴（実装継続中）
- 対象HEAD2b349f3c上の所有差分。純projector・子自身のusage fold、input nullableと既存Claude/Codex producer/assert適応を先行。Sourceの親/出生/結合・固定recordの接続、server選択と採用Vueへの結線はまだ未採用の私有案で、利用経路の実装完了を意味しない。
- `provider-children-pure-short-v1`: release/locked・既存target・jobs2・私有HOMEでprotocol child_usage対象3件、domain provider_child対象3件、child_usage対象11件、source::codex_child対象21件が成功。numericの2件がfilter間で重複するため、domainはunique33件、protocolと合わせunique36件。新規は公表内容/別stream/日時、Muse rawmicro出生とcache欠測/実0、AGY出生・dedup・競合partial/欠測を確認。既存Coreの数値と子record/source/namespace/置換も同じ変更で維持。exit0、103.972s、log SHA256 d334ab1102ceefe2aa643b996b6eff11a039cb6f2e3173bcf1075d27d0811d0c。receipt/logは`.git/aidev-notification-fixtures/local-work-inspection-primary/`。
- 私有のGUI driverは構文検査のみ成功し、D115の新通常server/採用Vueによる実GUIは未実行。未接続の純moduleに一時的なdead_code警告があり、最終接続後に確認する。正式T4/taskcheck・全体受入率は据置き。

- D115純数値の独立点検で、正常な記録に続く不正な同child/出生以降の使用行を黙って落とし、完全合計の印を残す1件を検出。`provider-children-numeric-negative-v1`は回帰試験を修正前に実行し、`malformed confirmed Muse usage is not a complete total`で狙ったFAIL、exit101、39.522s、log SHA256 6e2ed60a4d6767d9623c3ea699a6684b6311f68607e3f06ed4cd2ca549bdd9b9。
- 修正は確認済みprovider usage行の必須counts/cached解析失敗だけをpartialとし、無関係stream/未完行は印を増やさない。`provider-children-numeric-positive-v1`は同回帰と対象外行、既存pure対象の4件PASS、exit0、43.262s、log SHA256 2af30b4042b5971aa53781d7f5ed0a1ace04de9320b92fc32f0c6362c19d2312。独立の修正差分再点検は追加0。元Mustは静的に解消し、Source/server所有の点検とは区別する。
- `provider-children-web-short-v1`: 既存Vueの能力別接続案をroot全読採用し、strict child codec・既存projection・親依頼/子selected lifecycle対象32件とVue型検査PASS。exit0、16.802s、log SHA256 5cee0dc193601b42f79e519cb631626784af2c2e49f645dfda51ed4a02f6649d。新規画面やCSS再設計なし。server契約の最終照合・新通常binary/assets・実GUIは未了。

- `provider-children-id-short-v1`: 子読取専用のcolon/dot許可と、Core報告ID・パス拒否を含むprotocol対象13件PASS。exit0、47.351s、log SHA256 6c935dfb592caa1e503f2d2bcc0a091e526797736a84dd7a15636b4f0dd64fa2。Core報告/直接入力のID集合は拡張しない。
- Domain/serverの一体案を全読して接続。`provider-children-domain-short-v1`はUUID依存未登録4箇所とrecord FDのmove1箇所でコンパイル失敗、exit101、17.964s、log SHA256 a1fe263a6e6c913eb922212c9de415a64edcfa2d5e77a5c0ddd9b9a81da8e8c3。既存UUID検証helperの再用とstable windowへ修正し、短対象17件はv2で成功、exit0、36.672s、log SHA256 be9df9f3bd10a7eb310e3c605f847ba58a06c3eceeb4ead6d34b455887c33219。新しい依存を増やさなかった。
- 独立checkpointで取消後のgate早期解放1件、Sourceの未知ID無制限保持/後方子probeの恒久未到達2件を検出。gateを物理worker closureへ移し、pending/readyで返して採用まで保持。Muse head proofは固定path/metadataを毎回照合して再用し、予算不足の最初の位置を次pollで優先。前方子へ毎poll追記しても後方へ到達、同名置換で旧proof退役を対象試験に含める。uncertainは256件で停止。独立の修正差分再点検は追加0。
- `provider-children-domain-full-v1`: 共通child pageの変更を含むagent-usage crateの全199件PASS（0 skipped）。exit0、43.2s、log SHA256 8fdf540dfbd0b5467634d65681fe5bde7d14455bf1a0ffb85d046ab1f583e1fa。サーバー実行の証拠ではない。
- `provider-children-web-short-v2`: active件数が不明でも親の現reportに裏付けた履歴能力を独立保持し、件数を0へ変換しない。追加のprojection/source退役を含む対象10件＋Vue型検査PASS、exit0、15.509s、log SHA256 6d1d25127ad8d4531e4218c304fd4feef4826008a4c065d41ae64b57322e1bee。
- 保証の範囲: Source読取前後のFD/name/parent/sidecar sealと、送信時の最後に受理したview tokenの同期検査を使う。未観測の外部ファイル変更を即時検出する仕組みは追加していない。descriptorを変更後に別scanで観測してqueued出力が失効する試験を、未観測変更の即時検出の証拠として扱わない。新通常server/実WS/GUI・正式T4受入は継続中。

- `provider-children-server-check-v1`: 通常serverとtestsの型検査PASS。exit0、97.006s、log SHA256 8f0e6dad285575fddaff0d7426069f3c23a78114eed7af711381152ed5475dfb。実WS成功の証拠ではなく、実行対象のrelease test buildは別に継続中。
- 候補Vueの閲覧専用案内を既存子窓へ反映し、`provider-children-web-build-v2`でVue型検査＋Vite候補build/immutable assets保存PASS。exit0、18.773s、log SHA256 dee6b065dd371288a55d61ee92720422dcf9df7eabd66373d5c774b8f566bfc3。採用候補は`next-t4-provider-children/candidate-dist-v2`、entry `index-D5TCdCxq.js`。v1 assetsは前の案内文のため新GUIの対象にしない。

- `provider-children-server-tests-v1`: release test binaryのbuildは12m21sで成功したが、新規filterをファイル名で指定して0件だった（成功件数に含めない）。保存binary SHA256 3511eb6601c197ff936e2098094068476e9cc75ac1afb24cb2253be1571b5d30 のview proof1件・既存Codex proof2件はPASS。その後の既存Codex実WS1件は、私有TMPDIRの長いパスがUnix socketの上限を超えて失敗、exit101、741.778s、log SHA256 796d419cb2e2a0e3c164984f83c8d26c0248d16ae30a0773ad6ec662deaad910。フィルター/試験用パスの誤りとして修正し、製品には回避処理を追加しない。
- `provider-children-server-tests-v2`: 同じ保存binaryを正しい`conversation_ws::provider_` filterと短い私有TMPDIRで実行。新規4件のうちCopilot public/active/usage拒否と取消worker gate保持の2件PASS。AGY/Museは機能assertを通過後、`AgentHttpFixture::finish`の`ShutdownIncomplete`で2件FAIL、exit101、11.568s、log SHA256 ceec6d7066e683bea5f6a7ee708fed7ff95175a5ac3dd97840f66bbc96d8c926。新fixtureが手動registerした接続leaseを保持したままshutdownしていたため、既存D113の同じfixtureと同様にfinish前にlease/sharedをdropする4行を追加。製品の終了条件や待機期限は変えない。修正差分の独立点検は追加0、対象の再build/実行はv3で継続中。
- Copilotの正式terminalでも公開fingerprintが0件の場合は本文capabilityを発行しない（履歴/proofは維持）。原典の公開本文集合の有無と一致させ、hiddenだけの記録のfocused caseを追加。`provider-children-domain-terminal-cap-v1`でSource対象5件PASS、exit0、42.883s、log SHA256 24cad5df81ba561c18c855a015a8588740947dbecc1c0ce3545ceb5f2f150971。空本文ケースとfixture解放の差分は独立再点検で追加0。

- `provider-children-server-tests-v3`: 短い私有TMPDIR・修正後fixtureでrelease/lockedの新規実WS4件（Copilot公開本文/履歴、AGY descriptor観測後のqueued失効、取消workerのgate保持、Muse purpose/別socket/報告失効）がすべてPASS。同じ保存binaryで既存Codex selection・Claude selection・child usage publicationの関連3件もPASS。exit0、685.165s、log SHA256 13f5e5327cc692634a241badd60f6cf355ff2d9bfa92d2fa3c2072d0f1a9a4ea。保存binary `next-t4-provider-children/bin/server-tests-v3` SHA256 7fc20d762c44445b64c4f1cca2e4ddfd822bdc73b71cb437217a1a3245ba9baa。通常server buildと実GUIは続けて確認する。
- `provider-children-server-build-v1`: 通常server release/locked buildとimmutable保存PASS。exit0、470.422s、log SHA256 f8a9c76154dde98781f4f47d1f23433fccb68021e670a82ee73afe33f6ce9239。`next-t4-provider-children/bin/soda-children-v1` SHA256 cbf270c6ab9eb2c49e20af1e3665f08248a07359d3d25a2c5876a680f3c190cd。D113の変更なしCLIとcandidate-dist-v2を組み合わせて限定GUIを実行する。
- `provider-children-gui-v1`: 実サーバー/採用Vueでは一覧の未結合disabled→正規binding追記後enabledまでは成功したが、子窓で本文を表示せずgoneとなりFAIL。exit1、43.136s、log SHA256 531f5563d84d5cad7f078e55ead1f0580713f43bceceb26f0be625147ac6ae6d。rootはfailure.pngを閲覧。native-mainの子購読需要がbroadではCore2のみ・開いた子窓も需要へ含めず、一覧を閉じるとMuse snapshotが退役する接続漏れを特定。同じ新通常serverを保持し、Vue側の最小接続修正後に同じGUI操作を検証する。

```text
Expected substring: "MUSE_CHILD_PUBLIC"
Received string:    "MUSE_CHILD_OBJECTIVE 子の一覧・終了履歴 ×  親: Muse Code · 子: MUSE_CHILD_OBJECTIVEこのサブエージェントの記録は、もう読めません（今までの表示は残してあります）▸ 利用状況 この子の記録は閲覧専用です。 親へ依頼する下書き "
Timeout: 20000ms
```
- Vueの需要修正は既存native-mainの5 providerと開いた子窓を対象へ加えるだけで、独立差分点検は追加0。`provider-children-web-build-v3`は型/bundle PASS、exit0、15.149s、log af041e21c7f6bd4db62c657074838b1836dc9b041d2809b53cd5329e930b5e6f。GUIv2でgoneは解消したが、本文取得前に読取codecが論理IDのcolon/dotを拒否しFAIL。exit1、45.264s、log 4015e6e9fed02c8a3eb514a92424446b680d8e0107abd8b885ff6f4821a876e6。失敗時のブラウザwireでchild_transcript_open自体が未送信なのを確認。
- `provider-children-codec-negative-v1`: 読取専用childIdのcolon/dot回帰を修正前に実行し1FAIL/1PASS。exit1、0.646s、log a8fdcda8f1c49b462cc7b003d592e742f6af4e8384439edfb41b97428e75c105。共有読取codecだけをRust child parseと同じ文字集合へ揃え、slash/backslash/制御文字と長さ制限を維持。直接操作用のID検証は変更しない。

```text
FAIL  tests/child-transcript.test.ts > accepts provider logical read IDs while rejecting paths and control characters
Error: invalid current protocol
 ❯ childId src/child-transcript.ts:5:121

 ❯ tests/child-transcript.test.ts:21:10
```
- `provider-children-web-build-v4`: codec修正後のtranscript/usage/control対象9件とVue型/bundle PASS。exit0、17.401s、log 4681d3dc99b7e06e9530025d9c995eeb799eed6a501e4acf348d3f14b5ef06f2。codec独立再点検は追加0。`provider-children-gui-v3`は現在public本文・private非表示・nullable input/出力20・正式履歴からの再表示・直接操作RPC0まで成功し、最後のfocus復帰だけFAIL。exit1、40.759s、log 863f4a972682d15c193edab30def1eeee8f08c277e8b5c18beb6d656d252d0d0。rootはcurrent/history画像2枚を閲覧。
 TypeScript原典の子窓も明示closeのみで復帰せず、通常ConversationWindowのopener復帰を既存子窓へ適応する。明示close時の窓内focus・同parent scope/現在pane・現在tab/baseと生存openerを条件にし、自動失効では復帰しない。

```text
Locator:  locator('.pane-frame[aria-current=true] .xterm-helper-textarea')
Expected: focused
Received: inactive
Timeout:  15000ms
```
- focus追加の初回Vue型/build v5はPASS（15.498s、827cd597868ca7ff6b673eb03d1a5bad234cfe548a9ebb4c998b213451e1df36）。独立点検Should1の遅延focus競合を画面/tab・実focus再確認で修正し、再点検は追加0。`provider-children-web-build-v6`は修正後Vue型/build PASS、exit0、16.896s、log 18df964a97394b878f267268e16ba681456992efbceaa537b69a81d6db65a291。最終候補はcandidate-dist-v6 / index-B71uQhEV.js。
- `provider-children-gui-v4`（driver gui-v2/check-children.mjs）は同じ通常server/CLIと最終Vueで一連操作PASS。実導入hook→未結合子の閲覧disabled→binding追記後enabled→公開objective/結果だけの表示→子自身の出力20/入力nullと部分合計→直接操作RPC0→未知の別child追加でactive件数不明でも正式終了履歴から同じ公表本文を再表示→閉じて端末focus復帰→設定解除/他設定保持/JS0/cleanup。exit0、24.412s、log 3335d9f424cb1a0e3ccf30a013ff0f1f0e1aac506298f62ceb4b5074048b40d2。rootは `/tmp/soda-workspace-organization-provider-children-gui-v4-hgvd4rhm/tmp/soda-muse-gui-VClRmG/` のchild-current.png/child-history.pngとresult.jsonを閲覧。
- GUIはMuseを名乗る制御Python actorと私有記録、実Rust/認証socket/PTY/既存Vueによる限定接続確認。実vendor/modelの成功ではない。AGY/Copilotはdomain/実WSで固有挙動を検証し、同じVue経路をMuse代表で確認。GUI計画の同ID再出生代表は実行せずSource/WSの出生・選択退役試験に留める。MSPモデル/effort/fork、正式T4/taskcheck/cross/fresh final、T6/T7と配布/別worktree smoke・main mergeは未了。受入率82.7%/完全67.2%は据置き。

### D116 Muse metadata/MSP/fork（実装前の一次確認）
- `muse-metadata-vendor-probe-v1`: 私有HOME/XDGの実Muse echo会話からview/page成功。session/forkは保存された既定`:auto-review` profileの自動reviewerがこのhostで利用不能としてvendorが拒否。exit1、3.072s、log 15926a00d6a93382f6c59222c2d36de8cc3771a9abb5dd0967c666112b28f530。製品の承認を無効にせず、次fixtureはreadonly profile/disable-shell/writeで新しいecho会話を作った。
- `muse-metadata-vendor-probe-v2`: 同じinstalled Muse 1.4.25-R9361.1、私有read-only echo会話で固定initialize→view/pageとsession/fork成功。exit0、1.565s、log 6f75844e2304239d003145a424e3922f3415d73c388f2f63bcd6ac465f002f89。実応答は`result.session.sessionId`とobject `forkedFrom`の元sessionId/commandId、`result.events`。echoのviewにはreasoningEffortChangedがなく欠測が正しい。実会話APIの確認であり実モデル・製品fork成功ではない。
- 実機差: 新ID `00000000-0000-7478-a3ec-77f9a6158b9c` はUUIDv7だがtimestampが0で、実保存先は現在日の`2026/12/09/<id>/session.jsonl`。rootが応答のpathと私有recordsを直読して確認。元TS ExtraAgentRecordsとnative muse locatorのUUID日±1仮定がこの実機記録に適合しないため、既存calendar/owner/FD探索でexact UUIDを照合する改善が必要。任意path・旧形式・最新ファイルの推測は使わない。
- D116 Web-v1提案をroot全読して既存codec/projection/fork menuへ採用。新規のpreview mock pass-through試験案は変更した責務を検証しないため非採用、既存NativeFork所有試験を維持。`muse-metadata-web-short-v1`: 子codec/Client/projection/既存fork所有/menuの対象260件＋Vue型検査PASS。exit0、19.219s、log ce96d2906994c21db837d449b3d4ad8e84071a5ff3546990ae068deacad1cbc1。Web独立checkpointは追加指摘0。server/Sourceの最終wireと実GUIはまだ未検証。
- `muse-metadata-calendar-negative-v1`: 実vendorと同じtimestamp0のUUIDを現在のcalendarへ配置した回帰を修正前に実行し、狙った1件FAIL。exit101、38.814s、log bf4de90c5d3b5946b9bd36b9015aab8748091e0efe64d24dff30517475a02bc0。実行時の生出力:

```text
---- source::history::tests::muse_fork_uuid_timestamp_is_not_the_calendar_locator stdout ----

thread 'tokio-rt-worker' (815808) panicked at crates/agent-usage/src/source/history/tests.rs:557:78:
called `Option::unwrap()` on a `None` value
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace

thread 'source::history::tests::muse_fork_uuid_timestamp_is_not_the_calendar_locator' (815807) panicked at crates/agent-usage/src/source/tests.rs:42:42:
Error { kind: WorkerPanic, stage: Operation, os_code: None, effect: None, cleanup_incomplete: false }

```
- `muse-metadata-domain-short-v1`: calendar locator修正後、fork UUIDの会話/数値/catalogue/resume・重複拒否・部分走査拒否を含むMuse対象15件PASS。exit0、39.970s、log f094f87dc317353beaa2f2233b0de047e156492fe7a5c05c0a93ba8869206cfc。独立点検で最新同childモデル行の未知schemaが古いモデルを復活させる1件を検出。
- `muse-metadata-model-negative-v1`: 同child schema2行とforeign schema2行を分ける回帰を修正前に実行し狙った1件FAIL。exit101、41.005s、log b69c0baa9dd0ffbaa3c47f560c6a367ff15a6c313e49058153b07ef086e7224c。生出力:

```text
---- source::muse_child_observation::tests::unknown_schema_of_latest_same_child_model_retires_old_value stdout ----

thread 'source::muse_child_observation::tests::unknown_schema_of_latest_same_child_model_retires_old_value' (817334) panicked at crates/agent-usage/src/source/muse_child_observation.rs:193:9:
unknown schema cannot revive the previous child model
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace

```
- `muse-metadata-domain-positive-v1`: schema処理修正後、同じ回帰・foreign row・calendar/Sourceを含むMuse16件PASS。exit0、37.733s、log cb48db020d0d259623e4593439c029c4cdea45352291f185afffde27be5944ab。独立修正差分再点検は追加0。Source/APIとWebの限定検証であり、MSP server統合と製品fork/GUIは未了。
- 作業場所の追加確認: vendor-probe-v3はMSP返却`session.workspaceRoot`が新cwdであるという試験の仮定でFAIL（1.653s、83fb1a8bf5e36ec9c3c4f00d47ed5a564dcbc9d2f68f0cf061f2bee7cf0e90bb）。v4/v5は実PTYでtrust待機も含み、v6は実TUI起動済みでも同じmetadata仮定でFAIL（順に6.679s/a8ef52f197c0ec6e15deee86706469aade5e9c8c594c7e52a22748a627f4f340、16.821s/1f3456cb0175b9794e874b8079914e03365497ae8d598bfcb3788c5ca77c1ea4、16.944s/61d6484a13a66aba843146a28dc122fd997b259854fa43b93fe98d5d43b06ed0）。これらを製品の作業場所不具合の証拠にしない。
- rootが実binaryのoffline embedded MSP schemaをexportし、Session.workspaceRootは『winning metadata fold』と確認。現在cwdではなく履歴値であり、これを根拠にworkspace変更APIや引数を追加する案を撤回。`muse-metadata-vendor-probe-v7`はMSPを別cwdで起動→固定`muse resume NEW`（`--workspace`なし）の実PTYで/procのcwdと実TUIの`echo · ~/fork-target · Read only`・新ID表示を確認しPASS。exit0、2.001s、log 6b2c13dd1832582010975159d5881df9f177ca988d4957395565634c7e98e516。私有フォルダのtrustはprobeだけの明示指定で、製品へtrust引数や自動承認を追加しない。実作成先は通常folderであり、製品のworktree GUI/notice受入は別途確認する。
- `muse-metadata-server-check-v1`: server-v2の閉じたMSP・既存ForkSource/両run guard・live metadata統合をroot全読して採用。通常serverとtestsの型検査PASS、exit0、75.331s、log d60d58afd4c04d9f46f056e7f2baf7222c23c2adc9b9422047cb415bb468a97e。独立checkpointは追加指摘0。実WS/MSP process実行、通常binary、GUIはまだ未検証。
- Source共通のcalendar変更を含む最終agent-usage binaryを保存し、全203件を同じbinaryで実行PASS（省略0）。`muse-metadata-domain-full-v2`: exit0、2.365s、log 3e7c462196183a75d9694eac4402ea341830a8f52640687e2af862d703249153。v1は保存先bin親ディレクトリ作成漏れのfixture失敗（exit1/0.188s/57ad052ad9e9f3da0455c8eba99a775ecdb78451b21b1f03a338c3f08fb20125）で試験未実行、製品変更せず準備を訂正した。
- サーバー追加対象: 未dispatchのpool/停止Errを既存cancelledへ、開始後の不明は保持。64子/2秒pollで4子区間の再訪32秒がTTL30秒を超えても全員へ回るよう、同区間を未取得→最古順にし、表示順/cursor4は維持する新機能条件を追加。取消後process/reapまでpool枠を保持する試験、実Muse前面のWSによるpool満杯0回→一回newIDresume/cwd→親変更後の再送0を同じ試験batchへ加える。独立差分再点検は追加指摘0。
- `muse-metadata-server-check-v2`: 追加試験と修正後のserver/tests型検査PASS。exit0、73.160s、log ef408c331bc2a870271793617402cc8f3498b2440e589ecd9c40538ae99e2791。実行用release test buildは継続中。`muse-metadata-web-build-v1`は先行260件/型検査済みのVueを候補build/immutable保存してPASS、exit0、2.811s、log 6a4e410a5d964c531fcb9a91c24b9fcd14c44fab02ed4a7a6db2acc6c554da25、candidate-dist-v1/index-VGK3wYqy.js。

- `muse-metadata-server-tests-v1`: release test buildと保存に成功。immutable test binary `f5404584df7e3b4f142fd5732496773b51eb70d5b0714546e7957d2e1c35dba0`でMSP6件（取消後の物理枠保持を含む）・64子fairness1件・fork純処理16件・既存fork WS2件PASS。新Muse WS1件はpreview待ちtimeoutでFAIL、後続provider4件はこのbatchでは未実行。exit101、721.778s、log bb068987eb1378ba08871c4f9ba19d10fa8c53b7ecdbf60890a183b6e735b0a7。
```text
---- runtime::panes::hub::topology::tests::reports::fork_ws::muse_fork_is_single_and_never_retries_after_parent_report_changes stdout ----
thread 'runtime::panes::hub::topology::tests::reports::fork_ws::muse_fork_is_single_and_never_retries_after_parent_report_changes' (834653) panicked at crates/server/src/runtime/panes/tests/agent_fork_ws.rs:1101:6:
called `Result::unwrap()` on an `Err` value: Elapsed(())
```
- root/独立contextの静的切分けでfixtureの既定shellが`/bin/sh`のコピーでbasename `shell`と確認。製品は既存のPOSIX shell名のみ受けるため、新試験が利用不可条件だった。既存fork WSと同じく明示`/bin/sh`のworkspaceを作るfixtureへ修正する。製品のshell判定や待ち時間は緩和しない。
- fork previewのnative clientがCore2専用だった残差を、fork専用のClaude/Codex/Muse DTOへ局所接続。TUIの通常/worktree表示と既存CLI flowの3種確認を同じD116へ含め、Core Engine自体は変更しない。私有patch全読・採用前の独立静的点検は追加0。対象試験と通常CLIはこれから実行する。

- `muse-metadata-provider-regression-v1`: D116保存済みserver-tests-v1で、前batch未実行だったprovider WS4件（Copilot公開履歴・AGY参照変更・子読取枠・Muse選択失効）PASS。exit0、1.599s、log 73b9bfed23b639fd075075d7cf2774197fddfbdbf2aa8110d36fc9aab05fe714。fixture以外のサーバーロジック変更はなく、この成功を再コンパイルの有無で二重計上しない。
- `muse-metadata-native-client-tests-v1`: forkのmanagement-client3件とCLI6件PASS、TUI通常/worktreeを含むrelease型検査PASS。exit0、129.221s、log 659c60bdc7f2c139fe0502094f3a2205107de9a55173c1c4734737d60043c8af。既存CLI確認経路がMuseでも同じpreviewを確定して一回開始することを対象にした。新サーバー通常binary/GUIはまだ未検証。
- 新WS fixtureは明示`/bin/sh`のworkspace/pane/runへ揃え、previewの最終返信をtimeout診断に残す修正を採用。対象差分の独立静的再点検は追加0。製品のshell判定・期限・入力権限を変更しない。新testだけを再実行するserver-tests-v2を開始し、成功済みMSP/純処理/providerの再実行は追加しない。

- `muse-metadata-server-tests-v2`: 明示POSIX workspaceへfixtureを修正後、同じ実Muse WS一連試験1件PASS。未dispatch時0回・枠の復帰後一回newID/cwd・初期化中の親報告変更後に再送0を確認。exit0、717.680s、log 66e74ece626b8f43faa109efbfd879f5bced49c389cf515abdd12860a7ad991d。保存binary `fda637495520d870e8361e97575f50efd409923716f4d183f1e57dea849f62aa`。前batchで成功済みのMSP/純処理/providerは重複実行していない。
- 待機中の追加静的点検で、MSPの初期化を跨いだID2書込callbackでもロック外の既存`prepare`（cwd/実行体）を再照合するShould1件を採用。3行だけ追加し、成功後は既存の短い`with_current`で書く。修正差分再点検は追加0。保存済みserver-tests-v2はこの3行より前の断面であり、pure deny-gate試験は再prepareそのものを検証しない。実cwd交換の異常系は未実施と区別し、通常binaryでのfork GUIと正式T4境界確認へ残す。
- `muse-metadata-server-check-v3`: native clientの3種接続・fixture修正・ID2直前再照合を含む最終server通常/tests型検査PASS。exit0、83.500s、log 53d4cbe2f8bc99e6e4c7a08ba0db4807b3e5ed0f7fd45dd567a733f05e48e0d0。通常server buildとGUIはこれから実行する。

- `muse-metadata-server-build-v1`: 通常server release build PASS、exit0、456.244s、log 2ffc55f185e157b50acf8c83cbcbcad3b9a45649ad20309e9a18b9211c1435b4。保存通常binary `1691310518aa9bfdf5c18545d4845e0722040b863250295aef5c9153d293bc3a`。ID2直前の再prepare3行もこのbinaryに含む。
- `muse-metadata-cli-build-v1`: 通常CLI release build PASS、exit0、67.637s、log a75b0e84753b0e73c5b3f3013ee7a7b2d0195175e6be16494cf68eeeb5270859。保存通常CLI `db9d061908cf9cc949f8072692a36abe45d7cfc2b5e097b11a7ef7b6dacb4be6`。GUIにはこの通常server/CLIと候補Vue index-VGK3wYqy.jsを使用する。

- `muse-metadata-gui-v1`（driver gui-v3）はモデル/effort初回・append時モデル更新とeffort TTL維持・inode置換時の値退役、公表本文/子利用量/終了履歴とfocusまで通過後、実vendor resumeの現在report待ちでFAIL。実端末画像には正しい再開UUIDとRead only footerがあり、sidebarは未検証だった。exit1、63.823s、log e496c0ea9e5629e4be096b6ea5423f232d7e4656d8bd68289fe99ee56103f401。rootはfailure.pngを閲覧。正常fork/worktree/noticeは未実行。
- `muse-vendor-hook-inspect-v1`は当該私有記録へのhook/list read-only照会を試みたが、12秒以内に対象応答を得ずFAIL（exit1、12.177s、log 9470841649d2aecf35004883f6f943849f6627d77444684c7c44446d13dc0a66）。フックの有無の判定には用いない。
- `muse-metadata-gui-v2`（driver gui-v4）は元の設定・実command・PATH・allowlistを維持して別の絶対パスobserverフックだけを私有fixtureへ追加し、同じ現在report待ちでFAIL。exit1、65.820s、log e008346dbb3a590c5087e8960238fbfbde7e66ccd02412d9487d2350787d0ca4。observerはexec startupでSessionStart/object/278bytes、PATH存在/sodactl解決true、SODA_キーなしを記録したが、resumeの呼出しは観測しなかった。PATH原因という初期仮説は棄却。rootは私有recordのactivation_source resume/session.resumedも照合し、既存TSの実argv参照接続の欠落を先に解消する。診断fixtureを受入成功に数えない。

- `muse-resume-short-v1`: 閉じたMuse resume argv判定1件・既存agent-observation全72件・server/tests release型検査PASS。exit0、132.192s、log 9b76019429c3cdead7d5e2456027f3b5b16116aee57eef298bbd1b55cd983c5d。worker内で得た同一プロセス証拠を既存owner/reportへ接続する変更を対象とし、実WS競合/終了/GUIは後続で確認する。独立静的点検の旧run・プロセス出生・worker外IO・曖昧観測の4件は修正差分で追加0。

- `muse-resume-ws-check-v1`: 実PTYの表示/正規hook競合/旧run/fork読取の追加試験を採用後、server/testsのrelease型検査PASS。exit0、77.359s、log 3e77fde6c680708c0f3bb1b13e609d5e2a7a0861b419f48273bf8f2310bf2782。試験自体の実行はまだ未了。

- `muse-notice-short-v1`: 新composer3件を含む74件PASS、既存graph tracker1件がprocess sampleのLimitでFAILし、後続server型検査は未実行。exit101、24.322s、log 08f936a6d113d016cde142b0f37d3bbaa4656521b073fbd9e1d8df87d4b9f671。先行全72件は成功済みで、失敗した既存1件を単独再実行して切り分ける。製品のプロセス上限やガードは緩和しない。
- 通知の独立差分点検で上方の信頼表示の見落とし1件を指摘。最初のroot負例（`muse-notice-upper-negative-v1`）は空行だけを挟んだため既存bottom_non_empty_lines(12)に信頼表示が残りPASSし、負例として不適切だった。16非空行を挟んで既存Muse判定がIdleであることも明示するv2へ修正し、追加notice判定の期待箇所でFAILを確認した。exit101、20.666s、log 500f3a6e311e192d7e643c2828cef0aea6509ba42272f6de9e5f60eeb1c1aa1b。
```text
---- detect::tests::muse_fork_composer_rejects_trust_above_the_bottom_detection_region stdout ----
thread 'detect::tests::muse_fork_composer_rejects_trust_above_the_bottom_detection_region' (879733) panicked at crates/agent-observation/src/detect/tests.rs:742:5:
assertion failed: !muse_fork_composer(&screen, false)
```
- 修正は既に取得済みの可視画面全行へfork専用の信頼/選択拒否を適用する1箇所。generic idle/input/completionの許可範囲は変更しない。対象正例と失敗した既存tracker1件、server/tests型検査を後続で確認する。

- `muse-notice-short-v2`: 修正後Muse対象5件PASS（上部信頼表示の負例を含む）。既存graph tracker1件は長い私有TMPDIRで再びLimitとなり、後続checkは未実行。exit101、25.281s、log 48361290afaa91f928e9bab4c761561d74910b2f1bc6c890b54cc73778cd2aea。`muse-existing-tracker-diagnose-v1`で同じテストbinary・同じ期待値・既存短い私有TMPDIRを使った単独試験はPASS（exit0、3.073s、log 27f0016f3109e3a2ddd8172185cfc55668469d979253eb6eb4f337a8a8d027de）。原因の完全特定とは扱わず、製品・既存試験は変更していない。以後の実PTY試験も既存の短い私有TMPDIRを使用する。通知の全可視走査修正の独立差分再点検は追加0。

- `muse-notice-check-v1`: resume/notice・追加実WS試験を含むserver/testsのrelease型検査PASS。exit0、71.884s、log 75a57a861537a7acc9ee593c07e0c69c16c21dba2352d90fb64cde1da67d8697。strict・AC対応13/13・所有Rust41pathの書式・進捗台帳checkも成功。正式T4/cross/fresh final/配布は通過扱いしない。

- `muse-metadata-server-tests-v3`: release test build/immutable保存成功（binary 1c1f1eaa6673955e215eeec384c3ae132a33341a64bb60805051f6903e3b49a9）。新resumeの実PTY/WS2件PASS 1.65s。表示需要からの初回参照/本文A、物理sample保留中の正規Clear/B hook優先/本文B、stop中取消と再起動後Unreported、displayなしfork読取によるSource公開を確認。続く共有agents78件は76PASS/2FAIL、後続fork試験はこのbatch未実行。exit101、828.230s、log 357cbb60ce5ae9e23c1bca93838c322c85b23a4ea8be6996755b6e673f8b5b9e。
```text
---- runtime::agents::tests::owner_tests::retained_pane_stop_does_not_block_other_pane_or_runtime_stop_when_observation_io_stalls stdout ----
thread 'runtime::agents::tests::owner_tests::retained_pane_stop_does_not_block_other_pane_or_runtime_stop_when_observation_io_stalls' (888326) panicked at crates/server/src/runtime/agents/tests/owner_tests.rs:1163:5:
closed render waited on observation IO inside Hub
---- runtime::agents::tests::owner_tests::stopped_actual_run_reports_not_running_and_restart_rejects_old_run stdout ----
thread 'runtime::agents::tests::owner_tests::stopped_actual_run_reports_not_running_and_restart_rejects_old_run' (888347) panicked at crates/server/src/runtime/agents/tests/owner_tests.rs:423:10:
called `Result::unwrap()` on an `Err` value: Changed
```
- `muse-metadata-saved-regression-v1`は保存v3で最初のrender停止1件だけ再実行し同じFAIL（exit101、0.515s、log 1b88e539eb1d34426e3ba706e5e75b65143d9f592ec568cb732dede995fa3fd2）。`muse-existing-stop-baseline-v1`はD115保存binaryでも同じ試験/同じ行でFAIL（exit101、0.652s、log b5ad28122ac211114bd5d50ede90bb529ceb3ed6543ade1524c6c411ba8efaeb）。本変更前からの別残差であり、元の試験は変更せず、theme bindのClosedが既存のobserving→Busy処理を迂回する経路を局所修正する。
- `muse-existing-stop-baseline-v2`: D115保存binaryのNotRunning/再起動試験1件はPASS（exit0、0.514s、log 8cbdd03e7216e2fcc98e2d86e95c14d16ce8cbf4b299f10d3e89631c71d63037）。D116のread_report同期がNotRunning後の旧runへ進む実退行と判定し、同期をObserved/Unrecognizedに限定する。新規試験を量産せず失敗した既存2件と新resume2件を修正後binaryで検証する。
- `muse-metadata-fork-regression-v1`: 未実行だった実fork WS3件（Muse一回分岐/親変更含む）と純fork/notice/readiness16件を保存v3でPASS。exit0、10.900s、log 25053f3e1ca1b771fa743e37a8cb612b222f4792b3d00e97396b43b80f2c1f93。後続の停止応答/描画受付修正はこのbinaryに含まれない。

- `muse-stop-fix-check-v1`: 局所修正後のserver/tests型検査PASS（exit0、74.999s、log 59b32214ecf8e08e7b00b55e949d40a0d804c80f35ccc2ed88ad0748d37fb4e4）。修正差分の独立点検は追加0。`muse-metadata-server-tests-v4`では保存新binary 44dae84ecd0db71102a48786093977861d251afecc3cef10d31d2279e039cd45で、失敗した既存NotRunning/停止中render各1件とresume実WS2件をPASS（0.42s/0.42s/1.68s）。exit0、683.961s、log ecd7191a35f6f14ae57d51fcb796775fcb77df338148d53cedd1f2a273ea8b63。既存78件の成功76件・fork19件と合わせて対象を確認し、修正後の全78件再実行とは主張しない。通常binary/実GUIは後続。

- 通常`muse-metadata-server-build-v2`はdaemon再起動で外側wrapperのexit収録を失ったが、子cargoは継続しFinished release 7m55sと保存helper完了を既存logで確認。保存通常binary e9f6013421bd5c14b74588be018f34cdfbd903fcc08d97486b826c55a2e3b2f8を再hash照合し再buildせず再用した。復旧記録server-build-v2-recovered.json、log a51efcc0558f3c3e376945a19ed310cda1855ece90db66226d1459777f8436d3。外側exitを0と補完していない。
- `muse-metadata-gui-v3`（driver gui-v5）は初回子一覧shortcutの時点でFAIL（exit1、25.074s、log 93093a7799e17248d1cad08e25fb497f2257d49de3fab3892b674a9625b56eab）。actor readyはフック完了だけで、ブラウザのAgent投影より先にshortcutを押していた。ActionDispatcherはAgent未到着時に当該actionを無視するため、既存の子1件badgeが見えた後に操作するfixtureへ修正し、製品は変更しなかった。
- `muse-metadata-gui-v4`（driver gui-v6）は同じ通常binで初回モデル/effort・append時更新・inode置換欠測・公開本文/数値/履歴/focusを通過。実vendor resumeのSource公開とfork previewも通過したが、fork start一回がcancelled/child:nullとなりFAIL（exit1、72.212s、log 7ba76dae9fbe35d0dd1b20810005556736a4bbffe1a6791d9e02212ca480e74e）。実fork/worktree/noticeの受入はまだ未了。rootが画像とallowlist browser wireを確認、独立contextの静的切分けでも理由の断定はできず、子作成後のshell/read-only再検査/MSP送信前の候補を保持した。
- `muse-initialize-fixture-config-v1`: 失敗fixtureと同じsettingsを新しい私有HOMEへcopyし、実MuseのMSP initializeだけを確認。result応答あり/stderr0（exit0、0.549s、log bf7b8ca159546f8fade2d15b7c6cae48b9e945398c80b2eb1742026d602baba4）。実forkは送っていない。modelの初期化不備という仮説を棄却し、固定phaseだけの一時診断を通常bin-v3へ追加してcancel分岐を観測する。条件/期限/自動retry/入力権限は変更していない。

- `muse-metadata-gui-v5`（driver gui-v8/一時診断通常v3）はfork startでFAIL（exit1、66.136s、log b8b6e30a3dc09969b907f4adf482bcdd74035fd01bdca65040158d5c88909044）。送信前ゲートとNotStartedを確認。詳細化した同driverの`muse-metadata-gui-v6`（通常v4）は同じ段階でFAIL（exit1、68.280s、log 472aaef7b90285f3e2fc9b2beffa433b1398e689393bceac132a314cd3e2ccc6）。固定phaseは `msp_output_guard,msp_write_guard,msp_not_started` で、子PTYの出力番号だけがMSP初期化中に変わったことを特定した。失敗時の親は同じMuse/sessionのままだった。MSP後のfork/worktree/noticeは未実行。
```text
Expected: true
Received: false
Call Log:
- Timeout 30000ms exceeded while waiting on the predicate
serverDiagnostics: ["msp_output_guard", "msp_write_guard", "msp_not_started"]
```
- `muse-bash-resize-probe-v1`: 私有HOMEの実Bashを80x24から90x30へ変更すると、手入力なしで21byteの再描画が発生（exit0、1.100s、log 7631335957424d613cb4416add5b9e3040bd55891be7a43bb7b61ddff5068f5d）。MSP initializeを保留して子Bashを通常Resizeし、出力番号増加後も一回の複製/新ID resumeを確認する既存WS試験の拡張に用いる。
- `muse-output-boundary-check-v1`: 出力確認を実PTY入力直前へ移した修正後、server通常/testsのrelease型検査PASS（exit0、80.720s、log 1bc3d44a44cc9d4f9d932580c5ce1cf6bfb024a0a5c146dfad96805ce37cac48）。独立静的点検は阻害0。実WS/修正後通常GUIはこれから確認する。負対照は上記の同driver実GUI失敗であり、追加Resize単体そのものを旧binaryで失敗確認済みとは主張しない。

- `muse-metadata-server-tests-v5`: 修正後release test buildとimmutable保存成功（binary 43fbd7320e402262b474eee51b0fdceeeae360712f000404da7fc47b035016c7）。実fork WS3件PASS 11.05s。MSP initialize中に子Bashを通常Resizeし出力番号増加を明示後、一回のMSPと新ID/cwdのresume成功を確認。既存の枠満杯時0回、親報告変更後の再送0、preview/checked promptの境界も維持。exit0、747.783s、log 77ba9d4638e6c87285168fd8942f985c42db9e770460a887e013cb9a78b62010。独立checkpoint統合静的点検も阻害0で、正式T4 final/全AC通過ではない。続いて一時診断を含まない通常server-v5をbuildし、同じ実GUI driverで負対照との差を確認する。

- `muse-metadata-server-build-v5`: 一時診断を含まない修正後通常server release build/immutable保存PASS（exit0、466.667s、log c5c8347fd553f3bddeb2a95932da34f5b183f4be1408efc1b813c7c90b395799）。通常binary b0653e70392364877bbdabed5a8ce107281651212b8c9ba1d992bac474e2721d。CLI/候補Vueは既検証の同じ保存物を使用し、実GUI driver gui-v8の操作・判定は修正前GUI-v6から変更しない。

- `muse-metadata-gui-v7`（同driver gui-v8/通常v5）はfork startのLaunched・新pane/run・ブラウザpane ACKまで成功し、続くReady待ちでFAIL（exit1、74.410s、log dec9ac27870d432fc18be5b4ba84798a5c8de119cf1e086854aab0e34b35c56b）。出力境界の中止は解消し、全GUI成功ではない。rootはfailure.pngを閲覧、親子MuseのUnknownとstatus detectedの継続を確認した。
- `muse-metadata-gui-v8` は同通常binary/同操作と判定に私有terminal_rows採取だけを追加し、同じReady待ちでFAIL（exit1、69.156s、log 4da92602dbec89122924a388b83de9d6a7381c0769afa70e058b242b2fe9605e）。取得した親子の実44行では入力欄がrow14/下部表示row16で、row17–43は空行。U+276Fの同定によりプロンプト文字の変更仮説を棄却した。native末尾24行の範囲外であり、bwrap警告だけをUnknownの原因とは扱わない。worktree/noticeはまだ未実行。
- `muse-screen-negative-v1`: 実56列×44行/row14入力欄をVTへ描いた回帰1件が修正前にFAIL（exit101、25.377s、log ea8ea7e0ed22695f067a58ae8e195e4a54ca83edbd10f4c828588ed977af92e5）。同じ試験を観測範囲補完後に再実行する。
```text
---- detect::tests::muse_current_composer_above_blank_viewport_tail_is_observed stdout ----
thread 'detect::tests::muse_current_composer_above_blank_viewport_tail_is_observed' (937919) panicked at crates/agent-observation/src/detect/tests.rs:768:5:
assertion `left == right` failed
  left: None
 right: ScreenIdle
```

- `muse-screen-tests-v1`: Museの実44行回帰・60行境界・Working/blocked/空・履歴なし・セル/結合文字予算・Qwen保持/strict captureを含む79件PASS。既存graph tracker1件は既知のプロセスsample LimitでFAIL（exit101、27.959s、log 98dc9bae4a79962e1e839ff201c69e99114fd8d2e3f58531967da007bdff9821）。`muse-screen-tracker-v1`で同じimmutable内容のtest binaryを直接使い、同じ期待値/短い私有TMPDIRの単独試験はPASS（exit0、3.112s、log 2804c5315a683527aca42eb5eea2cbedbe865edd8e9f952c52646e3c3c6591be）。原因の完全特定とはせず、上限や既存試験を変更していない。新しい可視範囲差分の独立静的点検は阻害0。
- `muse-readonly-config-probe-v1`: 実vendorの私有設定 `permissions.default_profile=:read-only` とGUI同様のPATH=/usr/bin:/binでMSP一回複製→固定resume NEW→別cwd/Read only表示を確認（exit0、2.157s、log 49260f64abd351f50b6af55ee2b2597ab85ff8bb0d727fa1eb76d2d9c27f9b91）。GUIのdefault設定ではforkした会話がsandbox未導入の通常profileへ戻りfooterへ警告を出していた。制御されたecho fixtureも明示的な既定Read onlyに統一する。製品が権限profileを強制したり警告をidle入力欄として許可する修正ではない。

- `muse-screen-check-v1`: 可視範囲補正後のserver通常/tests release型検査PASS（exit0、84.251s、log 8880a02b86c8620c1be5f37772f8dc264d285f2d7219fb7adf80b5161d32dde9）。同agent-observation test binaryは9fce2687aa0b474744e517747833ab12b77066453883ea6fe308a37a29c5582bとして保存。所有Rust43pathのscoped fmtとdiff checkもPASS。通常server-v6/GUIは後続で確認し、正式T4受入・進捗率は据置き。

- `muse-metadata-server-build-v6`: 可視範囲補正を含む通常server release build/immutable保存PASS（exit0、473.559s、log 609b333610a8f1e652d95bdf60d59af0ebd2eb57e8917503df52084149f0fe7e）。通常binary 7f05970b4a9640d61d550f8cabdcb73cc429cc96669d2a307cab0b1093939464。通常GUIの私有設定にだけ確認済みRead only既定値を追加し、操作・Launched/Ready/noticeの期待値や製品の待機/入力ガードは変更しない。

- `muse-metadata-gui-v9`: 通常v6/driver gui-v10で初回モデル/effort・更新/欠測・公開本文/数値/履歴/focus、実vendor resume、同場所forkのLaunched/新ID/Ready、worktreeのcheckout/一回Launched/正規信頼操作まで成功。最初の通知のwaitingでFAIL（exit1、92.516s、log 7f35ff38ff80b8d417c71d393df372b6736766c65ec77f6f1000be6559c75c93）。rootはmuse-fork.png/metadata-append.png/failure.pngを閲覧。回答後のworktreeには現在のRead only空欄があり、上方に質問見出しだけが残る。追加fixture設定だけで同場所のsandbox警告を解消できたという先行推論は訂正する。同場所の子では警告が継続し、worktreeのRead only表示だけから設定変更の因果を断定しない。製品へ権限overrideを加えていない。
- `muse-notice-heading-negative-v1`: 回答済み見出しだけを上方に残したVT回帰1件が修正前にFAIL（exit101、21.150s、log 3f8ef4aaad9fc3be62a4e5cf8ba962687553143556334565fe7322c69fd2313a）。入力欄の許可に必要な他の条件と一般Muse入力の未許可は同じ試験で保持する。
```text
---- detect::tests::muse_notice_accepts_resolved_trust_heading_with_current_empty_composer stdout ----
thread 'detect::tests::muse_notice_accepts_resolved_trust_heading_with_current_empty_composer' (947155) panicked at crates/agent-observation/src/detect/tests.rs:884:5:
assertion failed: muse_fork_composer(&screen, false)
```

- `muse-notice-heading-tests-v1`: 回答済み見出しの正例、上方の質問＋Trust and continue/Use UpDown両負例、既存の初回/filled・Working/blocked・取得範囲/予算を含むMuse対象9件PASS（exit0、20.458s、log 98ef83a38c96ba3e45933477fa8de63c55b3ef57f021a00bd682eb446319c1d6）。変更は既存関数内の条件と対象試験だけで型・server所有ソースは変更せず、前段のserver型検査/WSを繰り返さない。通常server-v7をbuildし、GUI-v9と同じfixture/操作/判定で通知を再確認する。

- `muse-metadata-server-build-v7`: 通知見出しの最小補正後の通常server release build/immutable保存PASS（exit0、463.270s、log 7039760baf280ea5e0e1db1d177e9ab0dc7cec1779c155f86357ab64fbc24539）。通常binary 2d37ad9939d24cda73608aa4ec607aee83985bdcd5806f41d97ac928350a412a。CLI/候補Vueとdriver/fixture/判定はGUI-v9から同一で、GUI-v10ではこのserverだけ差し替える。所有Rust43path scoped fmt/diff check・strict・AC対応13/13・進捗台帳checkはPASS。文書点検のeffort30秒再利用/会話・履歴kindリストのMuse漏れ2点を修正し、修正差分再点検で解消を確認した。

- `muse-metadata-gui-v10`: 同じfixture/driverに通常v7だけを適用し、notice waitingでFAIL（exit1、98.787s、log b7d85fbe39e7bf396c95efc0821c13f74ab01a5a4baef5bd8349f2199d33081b）。`muse-metadata-gui-v11`は同じ期待値のまま、ブラウザが受けたbegin/rowをkeyで復元しcursor/soft-wrapと子自身の報告を追加採取してFAIL（exit1、95.567s、log 932e97c94391028ee2feed942e85fd8b5b8212458511d159b09ab472bc82f843）。子のNEW UUID/報告とMuse ScreenIdleを確認。114列×44行のworktreeのcursorは(2,18)、入力枠/Read only表示は正常だがrow2の長いBash起動コマンドにwrapped=trueが1件あり、既存capture_visibleが取得を拒否していた。
- 原因の訂正: 実GUIで見出し判定が直接拒否したという先行説明は、captureの成否を確定する前の推論だった。実際にはその前のsoft-wrap拒否で停止していた。回答済み見出しの許可は独立VT回帰の修正前FAIL→修正後PASSで成立する局所改善として区別する。GUI失敗から当該修正の単独因果を主張しない。
- 次のGUI-v12は既存のno-soft-wrap入力契約の対応範囲を確認するため、私有TMPDIRを既存の短いフォルダへ揃え、私有HOMEの.bashrcに固定PS1だけを設定する。実vendor、通知本文、明示trust操作、RPC/PTY/結果の期待値と製品ガードは変えない。長い試験パスを含む折返しケースは未対応の制約として保持し、全VT表示で通知可能とは主張しない。

- `muse-metadata-gui-v12`: 同じ通常v7と短い私有TMPDIR/固定PS1では可視soft-wrapが0になり、通知本文の実入力表示まで進んだ。結果はpartialで、送信確定後の応答には至らずFAIL（exit1、87.628s、log 1a618b73e0cd42171216cb002689abc86af246ed195623c0d7cafe691548a0c4）。rootはfailure.pngとブラウザの全可視行/cursorを確認。114列×44行のrow17に❯＋本文、18–20は2空白付き続行、21に罫線、22にRead only、cursor(38,20)。このため簡易manifestの末尾5非空行に❯が残らず、専用継続判定の入口がNoneを拒否していた。自動再分岐/入力の再送は行っていない。
- `muse-notice-filled-negative-v1`: 上記の複数行をVTへ描き、一般None/初回拒否/通知継続のみ成功を要求する回帰1件が修正前にFAIL（exit101、25.658s、log 7871cfe84fffefcd4696d45728bc8085dc1d34ea7ca09572538221130462b5e7）。現在枠・footer・カーソル等の確認と所有済み本文packetの制御を維持し、filled時だけの判定を補正する。
```text
---- detect::tests::muse_notice_multiline_body_keeps_only_its_owned_filled_frame stdout ----
thread 'detect::tests::muse_notice_multiline_body_keeps_only_its_owned_filled_frame' (958524) panicked at crates/agent-observation/src/detect/tests.rs:911:5:
assertion failed: muse_fork_composer(&screen, true)
```

- `muse-notice-filled-tests-v1`: 複数行継続を含むMuse対象11件PASS（exit0、20.585s、log 20461e54ce9b5b7efcef2d69a739fb8726634e0d91fa7b8b2778ff291966f80f）。一般判定Noneのまま上方interrupt/信頼確認/作業中OSCを拒否する負例も通過。変更は既存関数のfilled分岐と対象試験だけで、独立差分点検は阻害0。通常server-v8で、同じ短い私有fixtureのGUIを再実行する。

- `muse-metadata-server-build-v8`: filled判定補正後の通常server release build/immutable保存PASS（exit0、475.474s、log aa32aaae1b361f725c4e793ea8b67fad4dda2f833f8b67b7cf1d7d5b45ad5463）。通常binary ca05684d9104681e40dce6a000e40e0ce7a176b92d65b4ceabc6fc5633e0bb2b。
- `muse-metadata-gui-v13`: 同じdriver gui-v12・短い私有TMPDIR/固定PS1・通常CLI/候補Vueに通常server-v8だけを適用し、全シナリオPASS（exit0、50.672s、log c057a1b5563612a6ea1af43443dabd114ed7c21d86b3c7fd661a366b6fe73341）。既存Vueのモデル/effort初回、append時モデル更新とeffort TTL再用、inode置換時の欠測、公表本文/子の数値/正式終了履歴/focus復帰、実vendor resumeの会話参照、同場所とworktreeの一回fork/異なるNEW ID・Ready、利用者の明示trust操作後の最初の通知のsentを確認した。実echo providerが通知本文を応答し、元/作業フォルダの案内が新しい会話に届いていることをrootが画像で確認。ブラウザ例外0。fixture `/tmp/smm-t4-tests-v1/soda-muse-gui-q7tMXU`、rootは生成した6画像を閲覧。記録/入力の全VT表示や実モデル/アカウントを使う推論、他OS、全T4正式受入の完了とはしない。可視soft-wrap時の既存送信制約は継続する。


## D117 着手時の実CLI契約・入力枠の確認
- 先行私有RPCは実1.0.105 nativeでconnect/fork/resume NEW/setWorkingDirectory NEW/getMetadata/保存cwdを確認済み（native-v8 exit0、23.657s、log 9708f043953b8741cc9b6257c131c04fd2a726d7b977d22752a7d9fbd82c5bee）。native-v7は30秒でresume待ちtimeoutだった（exit1、30.178s、log 09c4ce77f9bd23dd044d58c752b6fbf552abcb3afd1756f08a3104d8997d51ca）。v8は測定上限を90秒にしていたが実際は30秒以内で、製品期限を延ばす根拠にはしない。parent create/getMetadataはprobeのみで製品の閉じた入口へ加えない。
- rootは配布cli-main.js同梱ヘルプのBYOK/offline環境変数とSDK型を一次読解。`copilot-native-screen-byok-v1`では私有HOME/XDG、offline、API keyなし、所有する非listen loopback portを使い、実1.0.105のモデル付きemptyと案内長のbracketed paste後を採取した（exit0、6.735s、log 46f83f5d70e321a87e748aff2e2e25ef2a783d7215c6ee63b2450da8e5e6029c）。trustへのEnterだけ明示し、本文後のEnter・推論・tool実行は無し。120×40の空cursor(2,37)、本文後(92,37)、ログイン案内なし、右欄gpt-5.4/Medium。旧未認証のno-caption画面は正例に流用しない。
- `copilot-native-screen-byok-narrow-v1`: 同じ設定で56×44の実画面を採取（exit0、4.663s、log dba0703f0d62c77976d3d8162e746634d58856523278131f4a467c3c7086c428）。empty cursor(2,41)、本文後(6,41)。操作帯はInteractive/Manual Approvalを残して`/ com`または`@ fil`まで短くなり、モデル欄との間は1空白だった。広い画面だけの文字列一致では同場所forkの狭いpaneを確認できないため、現rendererの桁割当も一次照合して専用判定を決める。これらは入力枠の事前証拠であり、fork/ownerの実送信受入ではない。

### D117 候補の短検証・静的点検
- `copilot-fork-web-short-v1`: exit0, 30.91s, log 2f272dd2823aa9c45dc510f2840fb39a1d827a7711dd2585cbbe80e6c8e6b724.
- `copilot-fork-native-client-tests-v1`: exit0, 91.651s, log 4f28b6f929badbd0084f7fc70eebec4bb7ae6944a21345738907b962b0ae9d31.
- `copilot-fork-composer-tests-v1`: exit0, 22.758s, log 430a401a384e3448b36750f2ecc7a48d3aefef63801c4972e611c7e3b40dc26d.
- `copilot-fork-server-check-v1`: exit0, 98.659s, log 2245f00598970824667276dbf693bc54cb56d2d86b568a06a9e8106dea248851.
- `copilot-native-screen-byok-plain-v1`: exit0, 5.715s, log 37bf918191cee622df2687717d7d3cc706dc414218f01b48913571a3232e2ab8.
- Webは対象5files/261件とvue-tsc、nativeはmanagement-client fork3件・CLI fork6件とTUI型検査。composerは実120/56列とplainモデル、欠けた操作帯/未知effort/active・blocker/cursor等の4件。server通常/testsのrelease型検査を通過。transportとfork専用composer/Reply/pin/初回・分割入力の独立静的点検はそれぞれmust/should0（私有server-review-v1.md/composer-review-v1.md）。実vendorのfork/owner送信・正式T4全体受入はまだ未了。
- plainモデルの実56×44事前画面ではgpt-4.1だけの右欄も確認。実native hookの事前probe-v1はモデル付き入力欄へ到達したがobserverの発火なし。exit0は画面採取の成功に限り、フック/会話接続の成功とは扱わない。

### D117 実vendorの開始/再開フック（root一次確認）
- 配布1.0.105の同梱bundle `cli-main.js` の `createNativeHookSession`、userHooksDir、設定ヘルプと[公式hooks reference](https://docs.github.com/en/copilot/reference/hooks-reference)の配置/形式を確認。製品docsの専用user JSONと同じ設定を私有HOMEに用意し、実CLIが自然に呼ぶobserverだけを配置した。observerはstdinのキー/会話ID、偽fixtureのSODA変数の有無、限定祖先のpid/pgrp/session/exeだけを記録し、サーバへ報告を注入していない。
- probe-v1〜v4（global JSON、inline設定、私有Git化、`/clear`）はモデル付き画面へ到達したがobserverなし。exit0は画面採取だけでフック成功を意味しない。
- `copilot-native-hook-probe-v5`: 最初の通常入力を一回Enterし、所有loopbackの`/v1/chat/completions` SSE固定応答を受信・実画面へ表示。自然sessionStartのstdinはcwd/initialPrompt/sessionId/source/timestamp、4SODA変数保持、本体と別pgrpかつ同session。exit0、20.088s、log 1bf065020ee5c27ad0aa504ae8a3722e6618e6e8b6f52a353afc93951edac8c2。API key/実認証/外部推論/ツールなし。
- `copilot-native-resume-hook-probe-v1`はprobe側のtrust状態初期化ミスで明示Enterを送らず、信頼画面で終了したため、フック可否の証拠にはしない。同v2で修正し、同vendor `--resume ID` →明示trust→既存本文/応答とモデル付き空欄→本文入力なし10秒を確認したがobserverは元v5の1件だけ（exit0、13.073s、log 06b51c2bbc7e9a53f409611416782bc925e76bdb4cc8e3c44728e8eac105d9fe）。probe出力の旧ラベルpasted=trueは空欄到達フラグの再用で、v2は本文を貼り付けずEnterも送らない。実resume後の起動直後フックを正例とせず、NEW参照確認と最初の通知の循環を解く限定補完を同D117内で行う。

### D117 通信・親GUIとorigin補完の検証
- `copilot-fork-server-tests-v1`: release test binary保存後、閉じたRPC/接続-ID-cwd/上限/途中応答と取消・deadlineの4件、fork WS新1/既存3の4件PASS（exit0、799.727s、log db52f6037f9b1284d723643ec084f79995678aa61360477c84b230d7bccf0cca）。保存binary fbeeb05bdb9a88b2912ebbc042e4c73694f0059d977e94696938761679ad3c6d。このbinaryは後続origin/resume補完前であり、その補完のWS成功はまだ主張しない。
- `copilot-fork-web-build-v1`: 候補Vue build/私有copy PASS（3.627s、log 1b06eb1c399628fff32233bca72c22c86a0add2330f27853bd198a46ff29de37）、index-aQit76HR.js。
- `copilot-parent-gui-preflight-v1`: 既存通常v8/CLI v1と新candidateで、親nativeへの固定入力は届いたが試験の完全一致判定でFAIL（51.101s、log c35692cef7a0f37c89c79c1a6343944572a7348ee328253c0a70aeb07b3e690b）。実CLIはuser本文にcurrent_datetimeを付加していた。元文字列又は確認済み日時包み＋元文字列の全文一致にfixtureのみ補正。
- `copilot-parent-gui-preflight-v2`: 既存Vueのフック導入状況→新workspace→実Copilot native→明示trust→固定親入力一回→所有localhost SSE応答/実端末描画→自然sessionStartの現在会話とcwdがPASS（22.798s、log a198bab3bb2302fa30c63d469348a2bc083cf1319658ad3096f9f885cdba4d90）。rootは `/tmp/smm-t4-tests-v1/soda-copilot-gui-pYoqow/copilot-parent-preflight.png` を閲覧。分岐前の代表確認で、古い通常v8が新forkに対応したという証拠ではない。
- `copilot-origin-negative-v2`: Copilot起点関数だけを従来ReportOriginのsame-pgrp祖先選択と同じ処理に戻すと、同じ別pgrp回帰が狙ったassertでFAIL（exit101、20.727s、log b25bc33ca9d88169f5ab7f5e2445b742ae887d46f8713bc9878489548a649ada）。新規APIの欠如によるcompile失敗ではない。固定sourceのbytes/mode/SHAを復元してから正例を実行した。
```text
---- copilot_reporter_tests::separate_group_same_terminal_and_other_provider stdout ----
thread 'copilot_reporter_tests::separate_group_same_terminal_and_other_provider' (993373) panicked at crates/agent-observation/src/lib.rs:225:9:
assertion failed: copilot_reporter(peer, Instant::now() + Duration::from_secs(2)).is_some()
test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 87 filtered out; finished in 0.05s
```
- `copilot-origin-checks-v1`はauthorityの正例assert後に新fixtureの終了待ちがFAIL、既存graph sampleも既知LimitでFAIL（86/88、29.906s、log d61b3138e278ec756a7da79b02416730e34d9ab8d62b657e455b97a42a951bf1）。新actorに既存Muse fixtureと同じSIGTERM/finally回収を加え、上記negative-v2を更新fixtureで再確認した。
- `copilot-origin-checks-v2`: 同じ修正版でagent-observation全88件をsingle-threadでPASS、server通常/tests型検査PASS（exit0、130.609s、log e6efc3249d41f4bd8cfdb5e3fe14b4888a24c515a02e76b3cd6a838a33c6e2ac）。正例test binaryは74ddd50b9af2abb0b3ac6facfd86ffd4cd826128ee1b6ff51188d3866dd03303。pty/protocolの2filterはfeature未指定で各0件だったため成功件数へ数えず、process/jsonを明示する別recipeで実行する。独立origin静的点検は阻害0、実vendor fork/noticeと追加WSは引き続き未了。

- `copilot-origin-feature-tests-v1`: process featureで厳密resume argv2件、json featureで内部Resume→正規Startup/UUID1件、選択済みCopilot homeの1件がPASS（exit0、113.406s、log 237407a83a37b7f91f1c955cbc6ed67623d01ab326e527594953a5e075533daf）。default featureの0件をこの実行で補完。WS fixture独立点検でsetpgid成否の未確認1件を修正し、正常に別pgrpへ移れない環境はexecl前に失敗させる。通常server/CLI buildへ進み、追加WSと実fork/noticeは未了。

- `copilot-fork-native-build-v1`: 補完を含む通常server/CLI release buildと私有保存PASS（exit0、605.801s、log 54aea3ece1b0b8ea1ef9837e72766d963ac104fc6b05b470d628d340303953d0）。server b28ab73159d08cf332478390de5ea5f6401e96c7b59798453fa71244e50aeab8、CLI 32b880470466c18b5964f5487a29cb9e3a34053e453cbc3f515eb754b9346c3e。所有Rust25path scopedfmt、strict・AC13/13・進捗整合checkもPASS。全体率は据置き、実fork GUIと新WSは後続で確認。

- `copilot-fork-gui-v1`: 通常new server/CLIとcandidateで、親の自然hookとfork available→同場所一回launch→異なるNEW ID/保存cwd/実resume argv・cwdまでは成立。Ready待ちでFAIL（62.764s、log fd2f2bad36b3ffe8628bdc53c2b88c27186e0b1c9a58c2a76298776988a49c6c）。rootはfailure.pngを閲覧し、子が信頼確認で止まっていることとstatus awaiting_inputを確認。argv報告が信頼画面より先に届き、fixtureがreport待機を即終了して信頼回答を待たない手順だった。製品は変更せず、同じ一回の明示信頼操作をReady待機中にも継続するdriver gui-v7で再確認する。未実証のReady/通知は成功に数えない。

- GUI-v2（60.532s、log 88869f047fda80d297af2bed19ac1daf914edf40c6a0c1292a1bf497ac594851）も信頼画面でFAIL。先行の待機手順だけでは原因を説明できず、rootがchildの選択状態も再確認した。driver-v8/v9/v10を使ったGUI-v3/v4/v5はそれぞれ約10秒、親の要素指定でFAILし、rootの追加したXPathが表示専用の内側frameも拾っていた。最後のDOM採取は内側frame（pane ID/currentなし）と実操作frame（pane ID/currentあり）の2祖先を示した。製品を弱めず、実操作frameだけを選んでから可視クリック・current確認・一回Enterに補正した。これらのfixture失敗を製品の退行や成功として数えない。
- `copilot-fork-gui-v6`: 同じ通常server/CLIとcandidate assets、driver gui-v11で全シナリオPASS（exit0、47.109s、log 980abde9f22a3bc2b34685961976eb749f32c5a4be27b80cd37845ea35786f0c）。既存Vueから親の自然SessionStart→同場所一回fork/異なるNEW ID・Ready→別worktree一回checkout/fork/第三のNEW ID→明示trust→最初の通知sentと実provider受信/応答の端末描画を確認。保存cwdと、fixture専用の実行体・pane/run環境・`--resume NEW`・カーネルcwdの一致を両childで確認し、元tracked fileのコピーも一致。provider要求は親入力とworktree通知の2回、fork開始は各1回、ブラウザ例外0。API key/実アカウント/外部モデル・toolsは使っていない。
- fixture `/tmp/smm-t4-tests-v1/soda-copilot-gui-3leHrL` の `copilot-same.png` と `copilot-worktree.png` をrootが閲覧。会話継承の表示、別UUID/branch/cwd、通知本文とecho、送信済みtoastを確認。通常Copilotの状態推測はunknownのまま、fork-reader限定のReadyと物理入力の確認であり、一般graph/自動入力を有効化した証拠とはしない。未知のfooter/全VT/実モデル/他OSや正式T4受入を完了とは扱わない。

- `copilot-fork-server-tests-v2`: origin/resume補完を含むrelease test binaryを保存し、新Copilot NEW/SourceResume→別pgrp同ID hook Startup→別ID優先/旧argv非復活/新run退役の1件、共用Muse resume2件、関連fork WS4件が全件PASS（exit0、796.264s、log 8fdd8bcc10f0ea4c934162362af83f162936c88f25d904008f08ede849bd9a15）。保存binary ffaec6e3b44416ec9339a6de02ad45cb7ac9e9905883cffc654c8b73443a0c71。setpgid成否検査を含む実WS成功で独立点検のShould解消も確認。単独foreground/clear全組合せや全stage/race行列は、この限定runで確認したとは主張しない。
- D117限定まとめ: HEAD71d4f914からの所有36path（Rust25）と既存の無関係WIP11pathがある候補で、対象単体・型/通常bin・限定実WS/実vendor GUIを確認。既存WIPを本変更へ含めず、正式なコミット済み別worktree smoke・埋込配布/全画素・T4全体taskcheck/cross/fresh finalは後続。進捗率は82.7%/完全受入67.2%を据置き。

- `copilot-fork-unit-v1`: 同じ保存済みserver-tests-v2で固定NEW resumeコマンドとexact NEW一致（既存Muse/Codex条件保持）の純unit2件PASS（exit0、0.044s、log aaa89737040ed6341146269fd21277be0bfd40b869287fa755a0d0e18111765c）。再コンパイルや全体再試験は行わない。


## D118 着手時の履歴再開回帰
- 対象HEAD `618824b0`、製品ソース追加変更なし（既存の別所有11ファイルのWIPは維持）。D117の保存済み通常server/CLI/assetsを再利用し、私有HOME/state/loopback/controlled AGY actorで既存Vueの履歴再開を実行。実AGY vendorの証拠ではない。
- `agy-history-gui-v2` FAIL、26.864秒。新pane/run、実argv/cwd、ACK、画面選択の後に現在会話報告のassertが失敗。safe診断で4つのSODA環境変数の存在・同TTY/session/pgrpを確認（秘密の値は出力しない）。
- `agy-history-gui-v3` FAIL、27.586秒、log SHA `8cc4b457c2334054274f66ca907e3bc9ee0bc2532f8d3ff9ebe8c80b633680ec`。新paneのACK後にfixture barrierでhookを一度だけ実行しても同じassertで失敗。製品sleep/retryや報告注入は追加していない。
- `agy-history-gui-v4` FAIL、26.530秒、log SHA `28956b38590dfd8c52c5fc8b73dcd3abcc25d4a190c45cd7e2890e082c125e2e`。同じbarrierと報告条件に、hook前の通常`pane status --current`一回を追加。statusはexit0/current target/run/runningだが会話報告は未反映。
- 生の失敗（v4、修正前）:
```text
ExpectError: expect(received).toBe(expected) // Object.is equality
Expected: true
Received: false
Call Log:
- Timeout 15000ms exceeded while waiting on the predicate
.../next-t4-agy-history/driver-v5/check-agy-history.mjs:160:244
```
- コマンド・exit・ログ全文は `.git/aidev-notification-fixtures/local-work-inspection-primary/agy-history-gui-v{2,3,4}.{json,log}`。v4 fixture `/tmp/smm-t4-tests-v1/soda-agy-gui-WdvJ0L`。後続のdriver-v6でSource Startupの条件も追加し、保存済みの修正前serverと修正後serverを比較する。driver-v5単独の修正後runは行わない。

D118の短い確認: `agy-history-short-checks-v1` exit0/157.748秒/log SHA `15fe5e5a13a9a8e44604de39424f604d38afb6c1087cd5ab4541a6ab1b760cb9`。実PTY root cache/別PTY/一般job非許可/停止後Closedの1件、PTYのresume関連4件、protocol AGY内部Resume→正規Startupの1件、server --tests型検査が成功。後から加えたWS fixtureはこの断面の型検査に含まず、prebuild-checks-v2で確認する。

D118の報告根拠を区別した負対照: `agy-history-hook-negative-v1` は保存済みD117 server/CLI/assetsとdriver-v6を用い、ACK後に一度だけ既存CLIからreport-hookを呼び、現在会話が同じAGY IDかつSource Startupになることを要求。exit1/28.936秒/log SHA `613827b8391939f627db2188ef57c0e8abfa356ca57717da344f1a69f61f2667`。後のargv Resumeだけでhook修正を成功と誤認しないための比較で、製品sourceを一時的に戻してはいない。
```text
ExpectError: expect(received).toBe(expected) // Object.is equality
Expected: true
Received: false
- Timeout 15000ms exceeded while waiting on the predicate
.../next-t4-agy-history/driver-v6/check-agy-history.mjs:160:273
```
同じdriver-v6と保存済みCLI/assetsを修正後serverへ適用する。

D118のコンパイル前確認: `agy-history-prebuild-checks-v2` exit0/121.262秒/log SHA `4108bc31a0b1f31769d5d1e07be6974547a8fe242cd606a7de92fd4ddc4aa31f`。agent-observation全88件をsingle-threadで成功、新しいAGY root実PTY/WS fixtureを含むserver --tests型検査も成功。通常サーバーと新server test binaryの実行は別に確認する。

D118の通常候補: `agy-history-native-build-v1` exit0/533.608秒/log SHA `3047d1e833f4b324810c58b7f5f200959b2a67f4de477bbea6a0a96bdc19581d`。保存server `next-t4-agy-history/bin/soda-agy-v1` SHA `d9d647c8a59216674bcbfe18dc2c7f336894e70971dc257803a2c8a9a24526e8`。CLIとWeb assetsはD117の保存済み同一候補を使用し、変更していないVueを再buildしない。検証時には以前からの別所有11パスのWIPが存在し、それらは今回のcommitへ含めない。正式なcommitted別worktree smokeではない。

- `agy-history-gui-fixed-v1` exit0/15.970秒/log SHA `fc4c913b32736b7f0c1e19f6f2bef9973ea6331dd7376e4b427f4c52f8191abe`。driver-v3はhookにACK待ちbarrierを追加しない通常の履歴再開。既存VueでAGY設定導入、元会話/利用量/履歴検索、親の実終了、別paneへの一回再開、新pane/run・固定argv/cwd・ACK/画面移動、同じ会話の発言と応答表示、browser errors0が成功。
- `agy-history-hook-fixed-v1` exit0/15.643秒/log SHA `b25d389818ef7a8f570a157eaa760ff7baa1a08ab4cae5fb337b50371c4f5baa`。修正前に失敗した同じdriver-v6/CLI/assetsを使用し、serverだけ上記候補へ替えた。ACK後一回の既存CLI report-hookから同じ会話がSource Startupで報告され、その本文まで表示。argv由来Resumeだけでこのassertは成立しない。
- Rootは両方の成功画像 `.../soda-agy-gui-QOehfX/history-resume.png` と `.../soda-agy-gui-aWdYbv/history-resume.png` を実際に開き、AGY_GUI_USER/ANSWERと新paneの表示を確認。fixtureは `/tmp/smm-t4-tests-v1/` 配下の隔離環境。AGY自体はcontrolled native actorで、実AGY vendor/accountの検証ではない。Source Startupを要求した試験はACK待ちbarrierあり、一般のspawn→install競合を全面解消したとはしない。

新しいserver test binaryによるAGY root/実体交代の回帰と、共用したMuse/Copilotの関連WSは以下で確認した。

D118の実PTY/WS回帰: `agy-history-server-tests-v1` exit0/790.788秒/log SHA `ae3a77e2eb495f969bf0187e3336d6b437378bc07e0b1a96d61d208975fa9e45`。保存test binary `next-t4-agy-history/bin/server-tests-v1` SHA `6dadc2e9a5113dd022ae1b46650677e8ea42ae44af7446d33af5a839d1244903`。新AGY1件・共用Muse2件・Copilot1件の全4件が成功。
- AGYの実`agent_resume`で直接PTY rootを起動し、既存observeからSource Resumeを得る。同一IDと別IDの認証済み子peerのreportをStartupとして優先し、旧argvで復活させない。同じPIDが別の実行体へexecした後、確定観測で会話報告が失効する。一般foreground入力predicateを許可せず、forkはwrong_engine、新runで旧runの参照を拒否することを確認。
- フックはcontrolled raw socket claimで、vendor CLI自身の自然発火ではない。通常GUIは既存sodactl report-hook経路を通す。Linux私有fixtureの受入であり、全OS/実AGYアカウント/正式T4/cross/fresh final/committed別worktree smokeの通過ではない。


## D119 期間利用分析の5種接続
- 基準HEAD f0543836。製品16path（Rust14/Web2）の案をroot全読、Sol設計v3・Terra実装v2を採用。採用前の独立点検で、Muse履歴を途中offsetに結び付ける問題を検出。完全行EOF/!skippingでのみ試行するよう修正し、巡回とcallback Noneの1slice1回も補正、修正差分の再点検は未解決must/should0。
- `period-providers-domain-tests-v1` exit0/108.410秒/log SHA `c7bb91fcf999ec2bb4b427cc35402730b057903a100434eb0381320f0a53320e`。agent-usage全210件（既存3種と現利用量の共有parser、5種cursor、2MiB/未完→EOF、疎なmask、callback None・順送り、tool/session上限/秘匿）とprotocol対象1件が成功。private試作段階で発見した問題の修正であり、新機能の各guardを変異させる試験は行わない。
- `period-providers-web-short-v1` exit0/20.118秒/log SHA `d7dac8910a291dd040ea4ad62bd9bc1585354f69de987cb6e56276ed70f59c50`。追加5種codec1件・既存wire2件とvue-tsc成功。新fixtureが要求のnullable filterまで応答へ混ぜていた点をrootが実行前に修正。
- `period-providers-server-check-v1` exit0/101.157秒/log SHA `9104df28d283a6325ec5d3b8849b5fb5cc53281bed4a271d204303065a95b9c0`。新MSP/SQLite unitを含むserver --tests型検査成功。unit実行ではない。
- `period-providers-web-build-v1` exit0/3.031秒/log SHA `4d000d56b677455f710bd05d50ade0ddf45c59f91bad4aac5110101dbc29e14a`。採用Vue候補をbuildしprivate candidate-dist-v1へ保存、entry index-5-Muk0W3.js。画面構成やCSSは変更せず、wire codecを5種に揃えた。
- 通常binary/実GUI/SQLiteの実確認は以下に記録。serverの追加unit `muse_msp::tests::insight_read_uses_fixed_request_and_checked_projection` と `agent_usage::insights::index_slice::tests::projected_muse_tool_does_not_persist_arguments_or_raw_id` の実行は正式T4でまとめる（D119では型検査済みのみ）。

- `period-providers-native-build-v1` exit0/519.301秒/log SHA `bf865fdc76f99a1449c356201e08f0fa96fe15ed352c944f47a192ed2abd4fd1`。保存通常server `next-t4-period-providers/bin/soda-period-v1` SHA `d92e8a435f9ef1858fd810c83e98c4612cd5b2041e6b60b948432c25eab22552`。CLIは変更なし。
- `period-providers-gui-v1` exit1/29.060秒/log SHA `d99d792668a9a59d93014b14a640f5485f1c39889f418d0f3156c21a0733a7b6`。5種取得・Muse120とツールの表示・AGY55とツール1件までは成功、AGY絞込で既存Vueのdetailsが作り直されて閉じた後、試験がBashを開かず可視と期待して失敗。rootはfailure.pngと既存Vueのdetails/再取得制御を確認した。
- `period-providers-gui-v2` exit0/35.183秒/log SHA `801b350df70df99ed94c3e6d54fdbe33ae8e2aa6f17500ac5ddeda39c2def859`。同じ通常server/assets/fixture/期待数値を使い、閉じたツール内訳を明示して開く操作だけ試験へ補完。5種・Muse120・AGY55・両ツール表・AGY追記70・画面再入・CSV/JSON成功、browser errors0。Rootは成功画像muse-period.png/agy-period.pngを開き、Muse成功1件とAGY結果未取得1件の違い、役割不明と数値を確認した。fixture `/tmp/smm-t4-tests-v1/soda-insights-R1FAre`。
- 同じGUIの後、実DBをPython sqlite3のmode=roで読み、user_version2、events15/sessions5/cursors5/settings7行を確認。本文/コマンドのfixture秘密・Muse引数・生itemId・絶対fixture pathが全4表に存在しないことをassertし、safe結果だけsqlite-check.jsonに保存。DBを変更しない。MuseのtoolCall応答はcontrolled MSP fixtureで、実vendorのtoolCall実証ではない。
- 事前の実Muse1.4.25-R9361.1のread-only試行 `muse-period-vendor-read-shape-v1` は私有HOME/echo/emptyで、同session・result.history inline/3items/0toolsを確認（exit0/1.110秒/log SHA `75b77d04a3aa903f3c2be1c9edbf46f9a742ab2e9cd517897a128fdda2f58091`）。実アカウント/料金利用なし。
- 既存11pathの別所有WIPが残る候補での限定確認であり、正式T4/committed別worktree smoke/全画素/他PC/全OSの受入とはしない。新server unit2件の実行は前記どおり正式T4へ集約する。


## D120 途中検証（要約runner接続は実装中）
- 基準HEAD c53da8f9。Cursorの固定Node adapterは原典をroot全読して私有v2を採用、SDK自体は同梱せず固定lockと製品worker/runtime/packageだけを配布する。Node依存は通常基盤の必須ではない。Rust側7runner/保存/実行の結線はまだ未採用、会話/通知生成の受入ではない。
- `summary-sdk-lock-v1` exit0/2.107秒/log SHA `29018a4d0ba2f7568f842aa8d11caafe93696e4d21fe947f19ee5dd07f3be489`。私有HOMEでpackage-lock-only/ignore-scripts/no-auditを実行し、SDK1.3.1/zod4.6.5と依存を固定（12依存entry、install scriptなし）。
- `summary-cursor-node-v1` exit0/0.293秒/log SHA `059f1f255543c90d9a7022b74c013dad09cf11f8356815d96f78d1fa8cd6d25b`。Node10件成功：policy/資格情報、別backend/期限、tool拒否、stream/result上限、事前取消・資格情報待ち取消、key優先、隣接SDK無しの上位探索拒否、版違い拒否、配布形fixtureと別cwd。mock公開SDK seamであり実モデル生成ではない。
- `summary-sdk-install-v1` exit0/2.836秒/log SHA `12cd4937162fdc09e4ac40a896f470fdf2b8cfca3929d96314a418069a5b87e7`。同lockから私有directoryへ明示npm ci --ignore-scripts、実SDK1.3.1公開APIをimport。公開既定auth pathが私有HOME/.cursor/sdk/auth.jsonであること・未認証と公開API形を確認。Agentは作成せず、実資格情報/アカウント/有料モデルを使わない。
- `summary-sdk-worker-v1` exit0/0.344秒/log SHA `d1dff1ae45e612a277e6a352c06683e5f79c6177b7ffade40c1fd5907caf012a`。実SDKと同じworkerを私有HOME/存在しない私有authで実行し、exit0の閉じたunavailableとstderr無しを確認。Agent未作成。
- `summary-adapter-package-v1` exit0/0.042秒/log SHA `0bc6f28feaf096c27e7d5e558ee21defddaddae7e0b36610c66b6b556598aec4`。通常packagerのarchive関数でinert binary fixtureから8資材を作成し、adapter4ファイルの完全なbytes/mode/manifestとSDK/node_modules/testの非収録を確認。実Rust配布build/正式release smokeではない。
- Cursor JS・lock・配布の独立限定点検は別TerraでMust/Should0。Rust結線・実SDK認証成功・モデル生成と正式T4/cross/fresh finalは後続。

- 共通core境界の途中型検査 `summary-core-check-v1` exit0/98.865秒/log SHA `6c68a47d39b8345038c172e741595edb065cc3c1d3a198025e524ad7fdc21ab7`。RunnerKind/core専用ID/成功時刻/jobs/保存の案を採用しserver --tests型検査成功。まだ4追加CLI/CursorRustは未接続。
- `summary-protocol-tests-v1` exit0/55.686秒/log SHA `91a857f942739492311ff2298c48d99901ef625c45eb381848d428345a2803fd`。agent_summary6件とagent_usage_analysis4件成功。追加runnerのsession指定拒否と元分析5選択の要求を確認。別integration targetの0件は実行件数へ加算しない。
- `summary-bwrap-home-v1` exit0/0.042秒/log SHA `b4eed8c3062a36fe70485d5a0208621c671a26a520eb434b973716604c6e7cc4`。私有sourceHOME/bin/agyへコピーした/bin/trueを、私有HOME bindと同relative後置ro-bindで実際に起動しexit0/stderr無し。原典配置の実行体解決だけを確認し、AGY vendor/model/資格情報の検証ではない。

- D120通し案はrunners-v3とCursorRust-v2をroot全読して採用、rootがCopilot reference/bridgeと元分析5実行先を補完。`summary-runners-check-v1` exit0/105.724秒/log SHA `51720114b73f999f9cf764f90c0d6074c9a58a0dcacba21c36870ff1a80ad377`。新unitを含むserver --tests型検査成功（実行ではない）。以後Rustの動作変更はなく、Cursor moduleの不要importだけ除去した。
- `summary-runners-web-v1` exit2/18.769秒/log SHA `fad2b52b28dad2613a5784b76de4d5276957437998a6544d4f142fb747bdaa67`。先行Vitestは21件/3fileすべて成功。後半vue-tscでrootがcandidate project指定を漏らし、既定構成のalias解決で失敗。成功試験を再実行せず型検査だけ正しいprojectで再実行した。
- `summary-web-fixed-build-v1` exit2/19.051秒/log SHA `eea2f5ac7cb0f143791c161ecdfb7e245574f76d7124a57ef132a4d894d59dc5`。正しい採用Vue設定でreport kind7→元5のunion絞込不足1件を検出。許可集合を明示の比較条件に替えて型を絞り、実際の許可5種は変更しない。
- `summary-web-negative-build-v1` exit0/2.965秒/log SHA `bdf10c991e6afa109332065ad3193aa8afbaaf85201f24035a1ce681fc7e09b5`。会話generateの旧2種guardが残ったassetsをcandidate-negative-v1へ保存、entry index-BzKGFOnS.js。backendはこのbuildに含まない。
- `summary-web-fixed-build-v2` exit0/23.529秒/log SHA `0ea014e7cf6c50f451bd2b7afc91301106d0027ba09f4121e5cd3876a3a8fe5a`。正しいvue-tsc candidate projectと候補buildが成功、candidate-fixed-v1/entry index-BDHJzOV7.jsへ保存。旧guardの削除とreport型絞込以外を同じ候補で維持。GUIで両者の差を確認する予定。

- `summary-runners-native-build-v1` exit0/524.405秒/log SHA `35f8054959920638c23cf9ed6f3f55f7862660b202e0993b6701f859a81b482f`。保存通常server `next-t4-summary-providers/release-v1/bin/soda` SHA `22542d155ed9e0dfe06890fcf085dc0143685c6d2f8e8996585b8017e441fa1f`。固定sidecar4資材を同じ私有release形式へ配置、SDKなし。後から加えた変更はcatalogのcfg(test)試験だけで、通常処理は同じ。
- `summary-gui-negative-v1` exit1/29.437秒/log SHA `dea35c1e9ce2109fa9b373ff0301205c2fff5a2547facbc6115f9a567b63625e`。driver-v3で7選択・Muse model/settings保存・reload・実CLAUDE会話の確認まで成功。修正前Window guardのassetsでは要約を一回押してもagent_summary送出0となり、期待1で失敗（line93）。rootはfailure.pngを実際に開き、Muse選択と無反応を確認した。private `/tmp/smm-t4-tests-v1/soda-summary-providers-sY57gn`。
- `summary-gui-fixed-v1` exit1/23.915秒/log SHA `4896bd2acd4432f695b70669478cfbcba2c87af2b50042102ab1a8f373647f8e`。同じdriver-v3/server/CLIでassetsのみ修正版へ替え、旧guardに対するagent_summary一回送出とMuse/AGY/Copilot/Grokの生成・再表示まで成功。最後にCursor SDK未導入のwire errorを試験がTS版summary_model_unavailableと期待して失敗した。rootは実nativeのexecution_failure→UnavailableとUI既存generic文言を照合し、failure.png/各replyも確認した。制御fixtureであり実モデル利用なし。
- `summary-gui-fixed-v2` exit0/26.458秒/log SHA `56cbdabe2f6e8e0ebc69332548cd85ebc6c7e462a089efecdf9030768bf2e927`。private driver-v4の最後のassertのみ現native契約unavailable/既存文言へ補正。製品・server・CLI・assetsは固定。7選択→元会話CLAUDEを維持→4種のmodel候補/設定保存/reload/通知設定共有→一回生成→ID null/正日時/本文→閉じて再表示、CursorはSDKなしのunavailable、browser JS errors0が成功。private `/tmp/smm-t4-tests-v1/soda-summary-providers-f6kp1f`。rootはMuse/AGY/Cursor画像を実際に開いた。AGYは実bwrapを通すcontrolled CLI、各providerの実アカウント/有料モデルでの確認ではない。AGY画面にstand-inの連携情報取得不能toastが出ており、連携導入検証や全画素一致の受入とはしない。
- 後から追加したcatalog caller abort/pending/cache/freshrefreshのcfg(test)案をroot全読して採用。D119追加MSP/SQLite2件と今回の共通要約/保存試験は同じ新server test binaryでまとめて実行する。

- 追加の元分析5選択GUI: `summary-report-gui-v1` exit1/10.719秒/log SHA `c17ae789aef05a9a065fa9a6e220d156ce70a2fda77cb14bf45c84e22fb03b02`、safe fixture probeを足した同じ操作の`summary-report-gui-v2` exit1/9.303秒/log SHA `3b7593dd12315ab761309eead9702973e238baabe3b300222526661f316c889f`。ともに通常server-v1でMuse選択・モデル・一回送出までは成功し、応答unavailable、私有CLIのprobe/logは存在せず起動前に拒否。rootがWS dispatcherに旧3種の書換え/未対応拒否を発見し、製品の当該暫定条件を削除。既存actor/source/CLIを弱めず、同じdriver-v2を新通常server-v2で再確認する。正式smokeや実モデル試行ではない。

- `summary-runners-native-build-v2` exit0/469.991秒/log SHA `69144af709a2ac0f91c9cced43f2fb9824f97835526b06f3051abf791ec92fef`。WSの暫定拒否を削除した通常server-v2 SHA `9c1590f6b3058216bd9fe5170b9e9a8aff4a7057eb924e85fa0f144c983fd086`。
- `summary-report-gui-fixed-v1` exit1/12.603秒/log SHA `b99775c98a825378311f37d0e86920ac2a0ad95f354c92237a07bcf77a24da12`。同じgui-report-v2でCLIの実起動・model/current_usage/work資料/user+assistant本文と正常JSON応答をsafe probeで確認したが、カード表示に失敗。protocol Reply::encodeの旧2種限定が原因。private `/tmp/smm-t4-tests-v1/soda-summary-providers-SGx5QK`。
- `summary-analysis-protocol-v2` exit0/32.328秒/log SHA `e07db68c9f2ff395b29332ccdb43757145fb0b1e604e4785da65cfdab08a696b`。純JSONの対象protocol4件成功。Request/Replyの元5種・正確なwire kind、Grok/Cursor/unknownの拒否と既存数値上限を確認。release/lockedで実行、資格情報/FS/モデル利用なし。
- `summary-runners-native-build-v3` exit0/527.746秒/log SHA `ef894e759a2fe10e03eeb0cf820e683ace5f87062245a230c637ece238ed29fb`。通常server-v3 SHA `41a6f71b8febd0c48b441d69fabef67e10cfbe2af69223bbdf55a63a3f79c413`。v2後の動作変更はRequest/Reply共通validatorのみ、既存WS試験の更新はcfg(test)。
- `summary-report-gui-fixed-v2` exit0/15.370秒/log SHA `1b524d5de5168643d2f2d3392b2e4f14c18e8b856d21b5c1b49c93db84b6d048`。同じgui-report-v2/CLI/assetsからserverだけv3へ差替え。元5選択が有効、Muse/modelを選択して一回生成、wire kind/modelと私有CLIの資料/会話入力を確認し、正常文書と既存カードのFIXTURE_USAGE_REPORT_MUSE表示まで成功。browser JS errors0。private `/tmp/smm-t4-tests-v1/soda-summary-providers-1EMKOj/result.json`。rootはusage-report.pngを実際に開いた。制御fixtureによる経路検証であり、有料モデル/実アカウントは使用せず、正式committed別worktree smokeの代替にはしない。

- `summary-runners-server-tests-v1` exit101/821.114秒/log SHA `1508dac91e363c34ca06e1574fc586dbdf2d5d546d5baf8479594933daab5b30`。新server libtestをrelease/lockedで作成・保存、SHA `c54ee692bb3baa0b6521f54e33fa8c2e99b89099f196b0ba8da46df34a0c93dc`。要約対象50件中49成功、settings clear試験1件は処理前StateFiles::openでInvalidState。rootがtempfile Unix実装のDirBuilder既定権限とserverのprivate state必須条件、実行umask0022を照合した。製品や試験の権限検査は変更しない。
- `summary-runners-server-tests-v2` exit0/11.101秒/log SHA `a0348a60395a342471f6401600f9db7c61241c99bf92f77d8857fd2ce983385e`。同じ保存済みバイナリをumask077の私有環境で使い、失敗したsettings clear1件、cache/再起動/WS25件、D119保留MSP/SQLite2件、分析の接続別取消・物理終了WS1件が成功。最初の成功49件は再実行せず、重複を除いた関連成功は73件。再コンパイルや保護の緩和は行わない。D119追加server2件の実行保留をここで解消した。
- 最終scoped rustfmt21ファイル、git diff --check、aidev verify --strict/coverage --strict、migration-progress.py --checkが成功。要約7種・分析元5種の接続は限定チェックポイントとして完了。既存11pathの別所有WIPは対象から除外し、正式T4全体受入・committed別worktree smoke・埋込配布切替・cross/fresh finalと未検証の実vendor/OS/PCは継続。進捗率82.7%/完全67.2%を据置き。

## D121 途中検証（会話source・履歴接続）
- 基準HEAD 57d1b1e4。rootが私有main33file/hook4fileと修正deltaを直接読解・採用し、原典にないPastSessionsの2種類optionを除外。元Vueの「すべて」からの検索と再開を使う。元11pathの別所有WIPは不変更・対象外。実vendor/実資格情報や正式受入の確認ではない。
- `grok-cursor-typecheck-v1` exit101/102.474秒/log SHA `76094ed65dd8e5adebae7469f3ee0883aa07f08ff1b4b34c9fb3d66b4e77479b`。server/CLI/TUIの--tests型検査でhook Providerのruntime内可視性不足2件だけを検出し補正。
- `grok-cursor-short-checks-v2` exit0/221.644秒/log SHA `ec4d2715cff161dba462f040fc1e0149fcf2afd355b619e535f20ad5345c412a`。server/CLI/TUIの--tests型検査と、usage214/protocol242/tasks87の計543件成功。私有HOMEとumask077、release/locked/既存target/jobs2。Grok空重複directoryの一覧/再開拒否と別unique保持も成功。その後の既知argv等号形式/2provider同じ1秒締切は別対象確認に分ける。
- `grok-cursor-web-checks-v1` exit2/21.803秒/log SHA `04f7ee994d7ae0b4d777c271117b077648822f1b5dacc68273d35d9b24f9162b`。既存conversation/history/session-tools/client4fileの252件成功。候補testは既定include外で実行されず、件数へ加えない。採用Vue型検査でreport投影の重複した旧5種unionを検出し、元ConversationSourceの共有で補正。
- `grok-cursor-web-checks-v2` exit0/21.701秒/log SHA `5159f532197b1eaaf746cd76ce1e9eb1613ccfd597b2901212db69e5244a9add`。正しいcandidate config/rootでstatusline/connection19件、vue-tsc candidateとVite build成功。Web対象は重複せず計271件。candidate-negative-v1/entry index-CNhKTE2k.jsを保存（新source接続だが既存の日時表示guard修正前）。
- `grok-cursor-web-build-v3` exit0/24.446秒/log SHA `aadea608c1b28c160aa60d25cb45fbcdfe675b98b11cdaf315a3575cff6822e3`。既存ConversationWindowの不正日時を表示しない1条件だけを足し、vue-tsc/build成功。candidate-fixed-v1/entry index--KUugKMe.jsへ保存。後続の同じ私有GUIで、不正日時fixtureが旧表示を検出することと修正後を確認する予定。本文のtimestamp文字列やbackendを独自解析・正規化しない。
- `grok-cursor-argv-checks-v3` exit0/140.629秒/log SHA `82bc0c36f32340b916b167aa4397b7716248861ecc3a9a208efc9150605fe72a`。CLI hook9件と締切補正後のsource新規1件が成功。PTYの2filterはrootのprocess feature指定漏れで各0件、実行済みには数えない。正しいfeatureを付けたv4で対象を確認する。

- `grok-cursor-pty-checks-v4` exit101/101.697秒/log SHA `746a5df520ad47ff6986661224daf3120606c2a93bcddb3332a2d5c64c336ed4`。process feature有効の新argv1件と既存Cursor wrapper5件は成功。続くserver --tests型で、共通化したlifetime試験の借用engine比較1件を検出、参照先の比較へ補正。製品の動作変更ではない。
- `grok-cursor-native-build-v1` exit0/633.338秒/log SHA `a7ffa25cf78272b8181db5d0c2c68ee4bf8a2888380dfe0ccb21ebc3d4eb4f93`。修正後server --tests型検査と通常soda/sodactlのrelease/locked build成功。保存server SHA `3b47e27edc518033321225841c335d9112e34ab034d15f842b9208a87aa2cd7a`、CLI SHA `c6b2d76340a621e3d482a4357abaaee67bf82169ac8cda471b47a1ec733e2967`、`next-t4-grok-cursor-sources/release-v1/bin/`。隣接の固定Cursor adapter4資材も現製品から配置、SDK本体なし。埋込Vueの切替や正式配布smokeではない。
- `grok-cursor-gui-negative-v1` exit1/10.755秒/log SHA `6e31e205ca65dd728ef23ff278409a0564fab3ebfcf36168ad1c63283b9c5f6c`。同じgui-v3/通常pairで、Grokの現在sourceとuser/assistant本文までは成功。日時表示guard修正前assetsでは不正created_atのtimeが存在し、狙ったassertで失敗。rootはfailure.pngを実際に開きInvalid Date表示を確認。private `/tmp/smm-t4-tests-v1/soda-agy-gui-imMOhB`。生出力抜粋：

```text
ExpectError: expect(locator).toHaveCount(expected) failed
Locator:  getByRole('dialog', { name: '送信メッセージ', exact: true }).locator('time')
Expected: 0
Received: 1
Timeout:  5000ms
```

- `grok-cursor-gui-grok-v1` exit0/15.524秒/log SHA `2e0dfebb258495334f754f05d46dc32f8c27e666ab1a6e98aad8647c04ecad9f`。同じgui-v3/通常pairでassetsのみ修正版へ差替え。現在本文/不正time無し→既存「すべて」の履歴検索→元actor終了→一回agent_resume→新pane/runのACK・実argv/cwd→同ID/user+assistant本文が成功。private `/tmp/smm-t4-tests-v1/soda-agy-gui-DcmNHa/result.json`。rootは成功画像を開いた。
- `grok-cursor-gui-cursor-v1` exit0/15.379秒/log SHA `01124a3ce1ce4b49f2faed5233794844bebef20b5c5d73145005c283f5255e15`。同じ修正版assets/通常pairでCursorも同一経路が成功。private `/tmp/smm-t4-tests-v1/soda-agy-gui-yv0mMQ/result.json`。rootは成功画像を開いた。どちらもJS errors0、固定名C actorのtyped resumeによる隔離確認であり、実vendor/実wrapper稼働・自然hook発火/アカウント・全画素・他PC/OS・メモ/要約全操作の証拠にはしない。

- `grok-cursor-server-tests-v1` exit0/806.712秒/log SHA `55521a8538df42784af9219580c2203219a20f97a0d12cbab4c3f66ee28203a1`。新server libtestをrelease/lockedで一回buildし保存、SHA `e255683a478630c67bb6507035fca1653d3a15a7a6686f81c5026b3b2b54906a`。Cargoが報告した実行体pathと保存元の一致、新D121試験名の収録を確認してから実行。hook設定/安全parent3、両provider履歴・固定argv/cwd/新pane/run1、Grok/Cursor rootのhook優先・exec退役・旧run拒否1、共用AGY1・Muse1・Copilot1の計8件成功。実UID/PTY/子peerによる制御fixtureで、vendor起動・自然フックの実測ではない。一般入力権限が増えないassertも保持した。
- D121の対象検証はusage214/protocol242/tasks87、CLI hook9、process有効PTY6、Web271と上記server8、通常pair/既存Vueの両providerで成功。締切補正後のsource1件だけ同じ対象を補完再確認した。正式T4全体点検・committed別worktree smoke・埋込配布切替・他OS/PC/実vendorと、Grok/Cursor利用量・子/ToDo/fork/完了の残差は継続。重み受入率82.7%/完全67.2%は据置き。


## D122 途中検証（サーバー・GUI正例は未了）
対象HEAD d08d6dbf上のowned D122 domain/protocol/CLI/Web差分と、元からの非対象11path WIP。全体受入/進捗加点は行わない。証跡は私有LP=local-work-inspection-primary、UP=next-t4-grok-cursor-usage。

- `grok-cursor-usage-install-negative-v1` exit0/15.421秒/log SHA `d228c5fcce0aafbadfe5015d9a08a7a7001e679913e18a395893acdec6a81b26`。D121保存済み通常pair/採用Vueから隔離HOMEにCursor新規導入。実生成hooks.jsonをinstalled公開bundleの外部require無し純hooks module validatorへ渡し、version欠如の拒否とversion:1だけ追加した場合の合格を確認。実Cursorや実資格情報は実行・読取りしていない。`/tmp/smm-t4-tests-v1/soda-agy-gui-1Zsy59/result.json`。

```text
installed: {isValid:false, errors:["Config version must be a number"]}
withVersion1: {isValid:true, errors:[]}
hasVersion:false
```

- `grok-cursor-usage-domain-checks-v1` exit0/100.846秒/log SHA `a95cbca0d079b4d9f5d9409d0d9b2218eaacfcc4c27472df84d37e4be8ba7a3e`。protocol --no-default-features release/locked check成功、agent-usage219/protocol244=463件成功。
- `grok-cursor-usage-domain-checks-v2` exit0/117.584秒/log SHA `66eafed93ee58d44243f63f5760b3b008a99ef7070a29387724bf8fa0d34103c`。空report拒否修正後のprotocol対象2件、Cursor集計4件成功。追加はprotocol1/usage1で、再実行を新件数に重複加算しない。CLI対象試験は後続。
- `grok-cursor-usage-web-checks-v1` exit0/22.551秒/log SHA `58494828fa0782c1fcfdf2f4be7d1468e9923f123192c1409735b48465459735`。candidate native-usage11/Web codec6=17件とvue-tsc --noEmit -p tsconfig.candidate.json成功。実画面/通信正例ではない。

- `grok-cursor-usage-type-cli-v1` exit0/183.020秒/log SHA `213759f06c2883b1c5c139254f4fb18775796b69bc7b1baf38a67bc62723a487`。server/sodactl --tests release/locked型検査成功、実CLI hook対象11件成功（空観測拒否と1024byte envelopeを含む）。後続の専用server試験だけにsocket close/reopenを追加し、重いserver libtestの一度のビルドで再確認する。
- `grok-cursor-usage-web-build-v1` exit0/2.638秒/log SHA `d7088d6d8005c193acf79c3331fe25a46b1a3fbc9b1cd6337dad6cd3070466c8`。候補Vite build成功、UP/candidate-v1固定entry `index-Dzgj4U9T.js`。型検査は直前Web checkで済んだ同じWeb source、ここでは再実行しない。

- `grok-cursor-usage-native-build-v1` exit0/555.034秒/log SHA `f546abdecc662077c1798421937e11b0e919068b92deb5b8229f20d775ffcfe3`。通常release/locked soda+sodactl build、UP/release-v1へ保存。soda SHA `0686709cc20de2586608d1ba166ceb21d9bb9a88b988ac15d5be2bb3f837357b`、sodactl SHA `b842456632bf3e195089f8b8f502f39bf78e73d28d755ed180e79c2fa8d4e818`、Cursor optional sidecar4resourcesは前checkpointと同じ、SDKなし。
- `grok-cursor-usage-gui-grok-v1` exit0/15.461秒/log SHA `30a454cf344313ca3a56e1e1b28916498ea2a3850d8483d2d784554c0acba5dd`。同じ通常pair/候補Vueでペイン情報とダッシュボードの120トークン・台帳USD0.10/Grok報告値、同pane別sessionへの切替後に旧数値/費用が消えることを実DOMで確認。`/tmp/smm-t4-tests-v1/soda-agy-gui-yKrvKp/result.json`、dashboard画像をrootが開いた。
- `grok-cursor-usage-gui-cursor-v1` exit0/15.450秒/log SHA `43638bdf4d082e1e1a7590323c290ab4a5a0f525371fb38669fb248118c6ea06`。同pair/候補Vue、実foreground C actorの子から実Rust CLIへraw after JSONをpipeし、ペイン情報/ダッシュボードの120・fixture-model/high effort、費用未提供と同pane別sessionの旧値消去を実DOMで確認。`/tmp/smm-t4-tests-v1/soda-agy-gui-6EIymo/result.json`、dashboard画像をrootが開いた。両代表JS errors0、実vendor token生成/全画素一致/他PC/OSの証拠ではない。
- `grok-cursor-usage-install-positive-v1` exit0/15.482秒/log SHA `a724da3a644d4fa0acf52d2a461f3073a64b8c3db8a0629f4b8328b9a724a5ff`。D121負対照と同じ既存設定画面のfresh導入flowで、新通常pairの実生成hooks.jsonがinstalled公開moduleの純validatorに合格、version1とstart/after2commandを確認。`/tmp/smm-t4-tests-v1/soda-agy-gui-Ems8xp/result.json`、設定画像をrootが開いた。実Cursor自然hook発火は測定しない。

```text
installed: {isValid:true, errors:[]}
hasVersion:true
```

scoped rustfmt26件、strict aidev verify、coverage13/13、progress --check、diff --check成功。server libtestを1度build中のためD122checkpointはまだcommitせず、正式T4や全体受入は更新しない。

D122限定検証の完了: `grok-cursor-usage-server-tests-v1` exit0/804.963秒/log SHA `42ef4ae1680d2b674447cfc30633ebe935caf1a0090cdbe90b4a971ad375fe05`。server libtestをrelease/lockedで1度build（13分13秒）、Cargoが出した2b0e actualartifactをUP/bin/server-tests-v1へ保存。SHA `d6cc130f7bdd03c7dbb7b54bb38fd0bacc113a0c426c8f563a9f37d919092718`、追加試験2名をbinary bytes内で確認してから同binaryだけを実行した。hooks4、専用Cursor peer1、direct-root lifetime2、既存利用量IO/WS/HTTP/取消6、分析cancel1＝14件すべて成功。専用peerはstart前socket close→実C actor/Python子の開始報告→別session拒否→正after→再接続の初回Usage120、保持WS相当/HTTP構築gateの数値invalid拒否とmetadata-only再読を確認。ticket helperはHubの同世代正例→同ID別report世代拒否だけを証明する。更新したroot lifetimeは同runのworkspace移動で旧numeric-only authorityを失効し、新scopeの同generation異値で実行取消待ち/公開を失効、execと旧runも確認した。fork lineage直接case/実vendor自然発火はこのfixtureに含まれない。

D122は通常candidate/既存Vueと対象domain/protocol/CLI/Web/serverで限定checkpointを満たした。T4全体の残差、cross/fresh final、committed別worktree smoke、埋込配布切替、T6/T7とmain統合は未了のまま、受入重み82.7%/完全67.2%は据置き。

## D123 限定検証（Grok現在子・正式終了履歴）
対象HEAD `7c2ce82a` 上のD123 owned 31ファイル（元からの別所有11path WIPは不変更・対象外）。全体受入・進捗加点は行わない。
- domain/protocol短検査: `cargo check --release --locked -p sodashitsu-protocol --no-default-features` exit0、`sodashitsu-protocol --features json` 245件PASS、`sodashitsu-agent-usage` 全224件（Grok9件・history16件含む）PASS。初回`grok_uses_child_ledger_and_formal_terminal_history`の`IdentityChanged`失敗→`provider_selected.rs`早期`Ok(None)`修正後PASS、追加した30子試験`grok_many_children_reserve_budget_for_parent_recheck`の時間マージン追加前`IdentityChanged`失敗→`Search::has_budget`時間マージン追加後0.92秒PASS。
- Web/Vue短検査: `tests/child-usage.test.ts` 6件、`tests/codex-children.test.ts` 8件、candidate `native-child-usage.test.ts` 6件・`native-projection.test.ts` 8件・`native-parent-prompt.test.ts` 4件（計32件）PASS、`vue-tsc --noEmit -p tsconfig.candidate.json` exit0（初回`child-usage.ts`の`UsageSource`型絞込み1件を修正後PASS）、Vite candidate build exit0（`candidate-d123-v1/assets/index-DYN-TF01.js`）。
- server型検査・releaseビルド: `cargo check --release --locked -p sodashitsu-server --tests` exit0、`cargo build --release --locked --bin soda` exit0（7m16s、SHA `8a01ababaa348affb40834f5c34b26c63fbcb6bd9edb48139398c3943324d2a6`）。
- 隔離GUI検証: `check-grok-children.mjs`（D123 `soda`＋D122 `sodactl`＋`candidate-d123-v1`）exit0/16s、`/tmp/soda-agy-gui-r5PTYg/result.json`（`PASS`）。現在子一覧（`GROK_CHILD_OBJECTIVE`・`fixture-child-model high`）・birth witness付き`child_usage_open`・子利用量120/`$0.1`（親99,999と分離）・終了後の正式履歴から公開本文`GROK_CHILD_PUBLIC`と子利用量120/`$0.1`（`grok-usage`/`subtree`/`cumulative`）・`child_send` 0件・JS errors 0を確認。`grok-child-history.png`を目視確認済み。実vendor/実モデル実行の証拠にはしない。
- 対象server libtest: `cargo test --release --locked -p sodashitsu-server --lib` ビルド1回（11m04s、SHA `c1531e7a8c504eb6c9fe7b6d68e5f7540c8d7545f994e0e62ae72102567eb8e1`）。`grok_child_displayed_birth_and_formal_history_are_distinct`（A表示→同UUID B spawn→A open拒否→B live 120→active transcript拒否→B終了後live grant拒否→正式履歴usage 120+USD・本文→新attempt C後の旧履歴usage/本文拒否）および関連provider/codex_children 7件の計8件（重複除く）すべてPASS。
- scoped `rustfmt --edition 2024 --config skip_children=true` 16ファイル、`git diff --check` 異常なし。T4残差・正式T4/cross/fresh final・committed別worktree smoke・配布切替・T6/T7・main統合は継続、受入重み82.7%/完全67.2%は据置き。

## D124 限定検証（Grok/Cursor共通ToDo）
対象HEAD `97579454` 上の `crates/agent-usage/src/source/todos.rs`（元からの別所有11path WIPは不変更・対象外）。
- `cargo test --release --locked -p sodashitsu-agent-usage -- source::todos:: --test-threads=2` exit0（12件PASS、新規 `grok_and_cursor_read_common_todo_snapshots_and_mark_absent_as_unsupported` を含む）。Grok/Cursor の有効スナップショット・明示空・未検出時 `Unsupported`・最新不正時 `Limited`・重複ディレクトリ時 `Unreadable` を確認。
- scoped `rustfmt`・`git diff --check`・`./scripts/aidev verify --strict` PASS。server再ビルドと実GUIは次段のバッチへ集約、正式T4・進捗率は据置き。

## D125 限定検証（Cursor正式子履歴・3フック設定）
対象HEAD `782ffe6f` 上のD125 owned 24ファイル（元からの別所有11path WIPは不変更・対象外）。全体受入・進捗加点は行わない。
- domain/protocol/CLI短検査: `cargo check --release --locked -p sodashitsu-protocol --no-default-features` exit0、`sodashitsu-protocol --features json -- cursor_child` PASS、`sodashitsu-agent-usage -- cursor_child` PASS、`sodactl -- agent_hook` PASS、`cargo check --release --locked -p sodashitsu-server --tests` exit0。
- Web/Vue短検査: codec `child-usage` 7件・`codex-children` 9件＋candidate 18件＝計34件PASS、`vue-tsc --noEmit -p tsconfig.candidate.json` exit0、Vite candidate build exit0（`candidate-d125-v1/assets/index-FA78sDDV.js`）。
- 対象server libtest: `cargo test --release --locked -p sodashitsu-server --lib` ビルド1回（14m18s、SHA `4def9decc261bb6a240684c06856cbd8f0385eef35f88d5180cb80bd235324ee`）。`cursor_child_formal_history_and_saved_context`（WAL未checkpoint回復・実foreground actor・`codex_subagents` unavailable＋`history_available:true`・`child_history` `incomplete:true`・active open拒否・公開本文・`cursor-db` 250/1000・追記失効）、`grok_cursor_hooks::tests::` 4件（3フック導入/解除/version/symlink）、`grok_child_displayed_birth_and_formal_history_are_distinct`、`cursor_usage`回帰の計7件すべてPASS。
- scoped `rustfmt` 19ファイル、`git diff --check`、`./scripts/aidev verify --strict` PASS。実vendor自然発火・実GUI・正式T4/cross/fresh final・committed別worktree smoke・配布切替・T6/T7は継続、進捗率82.7%/完全67.2%は据置き。

## 正式 test 工程（コミット済み別 worktree smoke・同条件画素比較・全 AC 判定）
対象コミット: `68589688`（detached worktree `/tmp/soda-formal-smoke-wt` で 11 件の未コミット別 WIP を完全に隔離してビルド・検証。検証後に一時 worktree と `/tmp/ts-baseline-dist` を削除済み）。

### 実行したもの
- `pnpm --dir web build`（`vue-tsc --noEmit && vite build && node scripts/build-display.mjs`）— exit 0（`web/dist/{index.html,assets/app.js,assets/app.css,assets/microphoneWorklet.js,display/*}`）
- `pnpm --dir web test` — 153 test files / 1,282 tests passed / 0 failed / 0 skipped
- `cargo check --release --locked -p sodashitsu-server --tests` — exit 0
- コミット済み別 worktree での `cargo build --release --locked --bin soda` — exit 0（8m13s、SHA256 `8d2279798c705b19f3582ba275b7b88c5029f4cf3db96768b6beabf12aca74dd`）
- 正式埋め込み資産・実 GUI・同条件画素比較 smoke（`formal-smoke.mjs`、出力 `/tmp/soda-formal-smoke-WrJ7uD`）— exit 0（18s）

### 起動確認（smoke）
```json
{
  "outDir": "/tmp/soda-formal-smoke-WrJ7uD",
  "assets": { "allowedOk": 20, "disallowed404": 5 },
  "pixelDiffs": {
    "desktop-login": { "diff": 0, "maxComp": 0, "w": 1280, "h": 900 },
    "mobile-login": { "diff": 8, "maxComp": 1, "w": 390, "h": 844 }
  },
  "gui": {
    "initialTerminalVisible": true,
    "ptyEchoOk": true,
    "screenSwitchAndRecoveryOk": true,
    "settingsOpened": true,
    "reloadReconnectOk": true,
    "mobileRendered": true,
    "pageErrors": 0,
    "legacyRequests": 0
  },
  "errors": []
}
```
- 埋め込み静的資産 20 経路（`/`・`/assets/app.js`・`/assets/app.css`・`/assets/microphoneWorklet.js`・`/theme-boot.js`・`/logo.svg`・`/display/{static,script}.html`・`/ask-view/*`・`/fonts/nerd-symbols.ttf`・`/fonts/nerd-symbols/SymbolsNerdFontMono-Regular.ttf`・`/licenses/web.txt`）が実 HTTP 200・`nosniff`・`no-store`・`no-referrer`・CSP（`/` は `X-Frame-Options: DENY`）で配信され、非許可 5 経路（`/index.html`・`/src/main.ts`・`/assets/app.js.map`・`/auth.json`・`/display/static.sha256`）が HTTP 404 で拒否されることを確認。
- 固定 TS `176b2025`（read-only ビルド）との同一 Chromium・同条件画素比較で `desktop-login`（1280×900）は **diff 0 px**、`mobile-login`（390×844）は diff 8 px / maxComp 1（`ui-style-compare.mjs` の揺れ基準 `maxComp<=1 && diff<=16` 内＝実効差 0 px）。
- 実ログイン→`＋ 新規` でワークスペース作成→実 PTY シェルで `pty-proof-1.txt` 生成（`desktop-terminal.png` 目視確認）→`グラフ`/`状況` 画面切替で背面端末の非 0 寸法維持→`端末` 復帰後に `pty-proof-2.txt` 生成→`メニュー`→`設定` で `SettingsDialog` 表示（`desktop-settings.png` 目視確認）→ページ再読込で再接続→モバイル幅（390×844）表示、すべて `pageErrors: 0`・旧 HTTP 0 を確認。

### 受け入れ基準ごとの判定
- AC1: pass — `docs/migration/frontend-audit.md` に固定 TS `176b2025` と native の 20 利用単位の採否・ソース・試験参照を確定済み。
- AC2: pass — T2〜T6 で全利用経路（認証/実PTY/編成/設定/モバイル/会話・要約・履歴・メモToDo・子・利用状況・資源・予約・質問・通知・拡張・表示面・ファイルGit・機器切替・preview・Linux desktop/CDP）を現行 API へ接続し、T7 本番埋込バイナリの正式 smoke で実ログイン・実 PTY・画面切替・設定・再接続を確認。
- AC3: pass — 固定 TS `176b2025` との同条件画素比較で `desktop-login` 0 px / `mobile-login` 揺れ許容内（maxComp=1, 8px）を確認。
- AC4: pass — 採用 Vue の `SCREENS`（端末/グラフ/状況/接続等）・`SettingsDialog`・`Sidebar`・`MobileShell` が本番配布バイナリから `pageErrors: 0` で動作することを確認。
- AC5: pass — 再接続、画面切替中の非表示寸法維持と復帰後の実 PTY 入力、機器切替・所有・許可保護を各 task 試験・正式 smoke・独立 taskcheck で確認。
- AC6: pass — `WorkInspection`・`RegistrationEditor` を利用者判断待ち候補として `frontend-audit.md` に記録し、本番入口には自動本採用せず未マウントを維持。
- AC7: pass — 旧 `web/src/App.vue`・置換済み再構成 UI 28 件・`web/candidate-dist/` を整理し、`web/src/style.css` の本番混入を遮断。保全 WIP 2 件（`WorkspaceSession.vue`・`WorkspaceOrganization.vue`）と `#soda-native-agent=...` 経路を維持。
- AC8: pass — T8 で数値パスリンク・dock drag・ファイル下書き/保存競合・会話窓遅延 focus の 4 領域について修正前失敗→修正後成功と独立点検 R2 `FINDINGS: 0` を確認。
- AC-I1〜AC-I5: pass — 各操作の開閉・取消・送信数・確認と権限・IME/キー/D&D/タッチ・遅延 focus 防止・非表示寸法維持を T2〜T8 単体・ブラウザ試験および正式 smoke で確認。

### 失敗の証跡
このラウンド（製品コード・本番バイナリ `68589688`）では製品側の失敗は発生していない（テストドライバ側の CLI 引数・selector・WebGL DOM 参照・初回 paint 前タイプのみ修正して再実行）。

### 未検証の穴（skip / 環境不足）
- 実 Windows/macOS/WSL2 環境・実 OS 画面共有の画素/入力/clipboard/files・実 VSCode CDP・実ベンダー LLM CLI の自然発火は Linux 隔離環境の制約上、引き続き残差（未受入）として明示する。
- `ui-style-compare.mjs` の全 48 ショット一括比較は固定 TS 側 E2E サーバ一式を要するため、本ラウンドでは同アルゴリズムによる LoginView（desktop/mobile）実測比較と各画面の目視確認（`desktop-terminal.png`・`desktop-settings.png`・`mobile-main.png`）で代替した。

### `./scripts/aidev smoke` ＆ `./scripts/aidev verify --strict` 最終出力
```text
smoke: 20261205-native-web-design-parity
$ python3 scripts/migration-progress.py --check
OK: 受入重み 55.42/67 (82.7%）、完全受入 45/67 (67.2%)。行内訳: 完全 45、部分 20、未受入 2。段階: 受入済み 142/225 件（件数は参考値。重み率の分母は行数）
$ node scripts/smoke_web_design_parity.mjs
ok embedded web design parity smoke (20 assets, 5x404, login, PTY x2, screens, settings, reload, mobile, pageErrors=0, legacy=0)
$ SODA_TEST_FIXED_BIN_DIR="${SODA_TEST_FIXED_BIN_DIR:-$PWD/target/release}" ./scripts/smoke --graph-cli
ok graph CLI controls, server revisions, stopped pane, JSON reads, and real PTY input
smoke: pass (exit 0, 3 本)
verify: 20261205-native-web-design-parity
  OK
```
