# Vueで手動ヘルパーの表示を開く際の調査メモ

- 現行 `web/src/components/PreviewViewer.vue` は認証済みの接続epochと表示対象を固定し、許可の作成・30秒更新・解除を持つ。表示候補・起動情報・iframeは未結線。`web/src/client.ts::previewViewerControl` と同じ管理WSの直列レーンに関連RPCをつなぐ。
- 固定TypeScript版 `176b20258b2082fa92b70abebc07e08e3023caef` の `packages/web/src/components/WebPreview.vue` の候補、複数の表示、選択、更新、閉鎖とフレームのsandboxを基準にする。固定版は「画面に提示した」時点でACKしており、Rust版の受理には現行の正常なブラウザー認可とアプリ読み取りを観測する。
- `crates/server/src/runtime/assets.rs::CSP` のフレームは現在 `'self'` のみ。固定版の管理HTMLだけに付く `frame-src 'self' http://*.localhost:*` と、ランダムなループバックOriginの厳密なVue検査、表示単位のiframe `allow` が手掛かり。成果物などの隔離CSPを緩めない。
- 実Chromiumは合成された親応答を使った最初の試験をループバックと判定せず、LNAで拒否した。実Loopbackの管理HTTP親と正確なiframe権限ではPOST認可と表示が通る。正規のHTTPS親、ユーザーのブラウザー許可、拒否時の表示はVue作業で別に観測する。[ChromeのLocal Network Accessガイド](https://developer.chrome.com/docs/modern-web-guidance/guides/security/local-network-access)
- ブラウザーの `load` だけでは応答コードや、同じフレームの実アプリ到着を親から検査できない。起動ページから届く許可済み親への確認と、初回アプリの読取りをどう結び付けるかを設計で決める。必ずcurrent epochと生成された厳密Origin、srcに対応する `contentWindow` を検査する。チケットやCookieをメッセージに載せない。
- 作業の次辺はブラウザーの操作と、別の自動ヘルパー起動。手動CLIからの実OpenSSH・実Chromiumのテストを一段下の回帰として保持する。
- 固定版 `packages/cli/src/commands/preview.ts` はペイン内から `preview open` を起点にできる。現行Rustのペイン内CLIは候補の登録・一覧・停止・削除・表示先の列挙。Vueからの開始とヘルパーの自動起動に加え、ペイン内の通常起点にも対応する後続作業が残る。
- アプリHTMLを生成したbootstrap DOMに流し込むと上流応答のCSPが適用されず、アプリの起動に見えても隔離の境界が変わる。正常なアプリは通常navigationで開き、親への確認に必要な最少の信号を用意する。
- 機器切替では `WorkspaceSession.vue::openPreview` が記録する接続epochとworkspace/pane/run/viewの組が既存の入口。候補取得・作成・前面表示・閉鎖でもこの組を権限として保持する。

## Chromiumで確認したこと

Chromium 153.0.8010.12を起動し、管理ページとループバックのアプリを別ポート・別Originの実HTTPで提供した。

- 親のiframeに `Timing-Allow-Origin` を返しても、正常の200と異常の502はどちらも `responseStatus == 0`。応答のバイト数は出てもステータスを分けられず、親から子のDOMを読む操作も拒否された。iframeの `load` と Resource Timingだけでは受理を決められない。[W3C Resource Timing](https://www.w3.org/TR/resource-timing/)
- ブートストラップで `location.replace('/')`、アプリで同一Originの `/app` へ302を返す実験では、最初のブートストラップ、`/`、`/app` が `Sec-Fetch-Dest: iframe` と `Sec-Fetch-Mode: navigate` で届いた。アプリのJSは `script` と `no-cors` で届いた。この情報はブラウザーの要求を見分ける条件として使える。正しいHost・許可Cookieと現行の案件の照合を別途保持する。
- 管理ページをPlaywrightで合成した先行試行は `ERR_BLOCKED_BY_LOCAL_NETWORK_ACCESS_CHECKS` になった。ゲートウェイの受入試験は実管理HTTPで通過した。通常の表示に使うCSPとiframeの権限は固定版の該当箇所と、現在のブラウザーの許可範囲を併せて調べる。[ChromeのLocal Network Accessガイド](https://developer.chrome.com/docs/modern-web-guidance/guides/security/local-network-access)

## 実装アンカー

- R1 · `web/src/client.ts::previewViewerControl` と `web/src/components/WorkspaceSession.vue::openPreview`。管理WS・接続epoch・作業対象を固定できる。UI候補と複数表示は固定版の `WebPreview.vue::register/open/poll/closeDisplay` を参考にする。
- R2 · `crates/sodactl/src/web_preview/gateway.rs::serve` はHyperの接続終了、`gateway/transport.rs::Transport::http` は実応答のステータスと送信本文を持つ。現在、通常HTTPは一要求ごとに接続を閉じる。成功したiframe navigationのレスポンスをこの経路で観測できる。ブラウザーには現行のブートストラップから管理の正規Origin宛ての認可の通知を送り、親側では `event.origin` と `event.source` を合せる。
- R3 · `crates/protocol/src/web_preview/offers.rs`、`runtime/panes/preview/preparations/offers_state.rs` と `helper/session.rs` には、正しいヘルパーによる登録と正しい表示元による取得・受理・閉鎖の所有権が揃っている。実アプリの書出しが成功した際の観測値を現行の依頼に置き、選択済みの表示元だけが確認できる構成なら、余分なアプリGETや広いCORS許可を求めずに済む。
- R4 · `runtime/assets.rs::serve_fixed` の管理ページCSPは現行 `frame-src 'self'`。固定版 `packages/server/src/http/HttpServer.ts` のループバック埋込みと、`packages/web/src/preview/helperProbe.ts::readLocalHelperProof` のOriginを一件に限定したiframeのallowを参考にする。
- R5 · `web/tests/machine-preview-helper.spec.ts` は実VueとOpenSSHの接続を立ち上げる。ゲートウェイの `scripts/smoke --preview-gateway` と共有する実アプリのHTTP/WS観測を使う。テスト用管理クライアントの受信はセットアップに使い、画面の合否はChromiumのDOMとChromiumが送った受理要求で判定する。

### 認可信号とナビゲーションの相関

Chromiumの分離した実サーバーで、`iframe.referrerPolicy='no-referrer'` の初回ブートストラップにはRefererが届かなかった。ブートストラップ自身の `Referrer-Policy: same-origin` と、管理ページから受け取った値による履歴更新を使うと、同じiframeの `/` と同じOriginの302先で、履歴に置いた値が予約Refererとして届いた。最終応答を `no-referrer` にすると副資源には届かなかった。実アプリのURLには元のクエリだけが残った。load順序はブートストラップ、認可信号、実アプリだった。この値を上流への要求から除外し、管理WSが期待するUUIDに照合する。
