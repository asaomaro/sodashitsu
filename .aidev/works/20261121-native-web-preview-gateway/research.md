# 調査 · ブラウザーPCのプレビューゲートウェイ

参照するTypeScript版のコミットは `176b20258b2082fa92b70abebc07e08e3023caef`。

- `packages/client-core/src/preview/LoopbackGateway.ts::listen/admit/path/authenticated/handle/close` は1件のプレビューにつき `127.0.0.1` の一時ポートへbindする。公開するオリジンは `p<32桁>.localhost` の直下の名前。接続元・Host・期限、予約経路、厳密な起動元、1回だけのチケットと独立のCookieを検証する。
- ブートストラップURLはチケットをフラグメントに置く。ページはCSP nonceを使い、履歴からフラグメントを消して固定の認可経路へ同一オリジンPOSTする。CSPに許可した親を置き、キャッシュ・リファラーを抑える。固定版のCookieは `__Host-soda-preview`、Path=/、HttpOnly、Secure、SameSite=None、残り期限を持つ。
- アプリからのHTTP応答では、同名のゲートウェイCookieとDomain属性を除き、他のアプリCookieは維持する。CSPの既存値を維持してframe-ancestorsを加える。アプリWSは事前の上流ハンドシェイクで選ばれたサブプロトコルをブラウザーへ返す。
- `packages/cli/src/preview/LoopbackGateway.test.ts` は期待外のHost、Cookieの重複、異なるOrigin、再使用、予約パス、資格の上流転送防止、WS失敗後の枠の再利用を検証する。
- `packages/cli/src/commands/preview.ts` は現行の `sodactl preview helper` の接続に、仕事の取得、期限の通知、ソケット回収を追加している。Rustの現行ヘルパー `crates/sodactl/src/web_preview/helper.rs` は明示選択・接続・10秒更新を持つ。既存の `ws_client` に同じリースのデータ操作を追加し、ゲートウェイ側は同じヘルパーの全データ操作64回/秒を割り当て、`capacity` を再試行可能な混雑として扱う。
- 段階案はローカルのチケットとCookieの認証、HTTP/アプリWS転送と手動ヘルパーの寿命、Vueからの表示と自動起動の順。アプリデータ接続はすでにサーバー側で許可済みの依頼に限定される。

Rustの `crates/sodactl/src/ws_client.rs::Socket::call` は一つの実WSで連番を割り当て、応答を読むまで同じソケットを排他的に使う。既存の入口を活かし、仕事取得・更新とアプリの操作を、一人の所有タスクに有界キューで届ける。ヘルパーのWSをストリームごとに分けると現行のリースと一致しなくなる。HTTP応答のヘッダーは最大4096ノードの閉じた型なので、既定512ノードを使う他のCLIメソッドと区別する。書込み後に接続が途切れた要求の再送は行わない。

手動ヘルパーが実際に使える入口になるよう、ゲートウェイの認証と既存接続でのHTTP・WS結線を同じaidev workの別タスクに分ける。ゲートウェイがlistenし転送処理を開始できた場合にだけ、現在の仕事へ起動情報を登録する。Vueによる自動起動は続くworkとする。

固定版の `PreviewService.ts::work` とCLIの `commands/preview.ts::helper` は、新しい仕事と `active` の依頼一覧を返し、消えたローカルゲートウェイを閉じる。Rustの `web_preview/preparations.rs::Reply::Work` は一件の `job` だけで、リース更新だけでは表示の受理後の終了を案件単位で観測できない。現在のヘルパーが所有する動作中の依頼を確認する短い制御操作を追加し、認証・現行候補・表示を物理送出でも照合する。リース更新の全体失効と、一案件の終了によるローカルリスナーの閉鎖を個別に検証する。
