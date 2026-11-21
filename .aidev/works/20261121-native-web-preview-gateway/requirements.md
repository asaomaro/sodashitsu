# 要件 · ブラウザーPCでプレビューを受け入れるゲートウェイ

固定TypeScript版 `176b20258b2082fa92b70abebc07e08e3023caef` の `LoopbackGateway.ts` と現行の手動 `sodactl preview helper` をつなぎ、利用者が指定したアプリをブラウザーPCの隔離したオリジンで使えるようにする。作業範囲は単一プレビュー用のローカルリスナー、起動情報、ブラウザーでの認可、HTTP・アプリWebSocketの転送と閉鎖。Vueによる起動と自動起動は後続。

表示元は自分の管理WSで `preview_watch` から表示先IDを得る。手動ヘルパーは独立した管理ログインとそのIDで接続する。現行の元依頼WSの `preview_prepare` に対応する仕事を担当ヘルパーが取得し、ローカルリスナーが利用可能になった後だけ起動情報を登録する。表示元が起動情報を取得し、ブラウザーで認可と初回のアプリ読み取りが成立した後、同じ管理WSで `preview_view_accept` を返す。

- [ ] AC1 · 隔離した実リスナーを `127.0.0.1:0` で起動し、ランダムな `p<32桁>.localhost:<ポート>` をHostとする。正しいHostの `GET /.soda-preview/bootstrap` がnonce付きCSPを返し、frame-ancestorsは管理サーバーがヘルパー接続の認可で決めた完全一致オリジンとする。チケットを本文・クエリに含めない。実Chromiumでフラグメントが消え、生成したローカルオリジンからの `POST /.soda-preview/authorize` によって、元の管理Cookieとは別のHttpOnly、Secure、Path=/、SameSite=NoneのCookieが出ることを観測する。
- [ ] AC2 · 同じ試験で `localhost:<同じポート>` を含む異なるHost、別オリジン・重複Origin、同名Cookieの重複、予約経路の別パス、チケット再使用、text/plain以外、2,048バイトを超える認可本文を拒否する。同一チケットの並行POSTは、一方の204応答だけにCookieを付け、もう一方は403となる。拒否中に上流へ接続せず、管理資格やチケットをログ・本文・リファラーへ出さない。
- [ ] AC3 · 未使用チケットで認可できる期限の直前と等号、認可済みCookieでアプリ経路を使える期限の直前と等号を試す。許可した表示の閉鎖か停止が発生する際、認可POSTの本文を途中で止め、そのリスナーとソケットを回収する。途中からCookieが発行されず閉じた受付は復帰しない。別リスナーは認可し続ける。
- [ ] AC4 · 実PTYの `sodactl preview register` でA/B別のアプリを登録し、ブラウザーPCの手動ヘルパーに同じ仕事を届ける。Chromiumから `POST /echo?fixture=1` に `native preview` を送り、別のSSE応答の最初の `data: first` が応答終端より前に届くことを確認する。WSは `preview 日本語` と `00 FF 01` を種別ごとに往復する。アプリの要求記録で `Cookie: session=fixture`・試験用ヘッダーを確認し、ゲートウェイCookieやクライアントのHost指定が送られないことを照合する。ブラウザー側では `session=fixture; Domain=localhost; Path=/` のDomainが除かれ、アプリが偽造した `__Host-soda-preview` は返らず、`X-Preview-Response: fixture` は残ることを確認する。
- [ ] AC5 · 同じ手動ヘルパーの制御WSでHTTPとWSの読取り・書込みを共有64回/秒に収め、混雑時にも別枠のリース更新、仕事取得と取消が通ることを確認する。データ操作の既知の `capacity` は待って再試行し、結果が不明の書込みは再送しない。Bの現在表示の撤回と別表示の実OpenSSH切断を別々に行い、対象リスナーと上流ソケットが回収されることを確認する。同じAアプリストリームで前後に異なるデータが流れ、同じAのペイン・run・端末WSから別の出力を得る。チケットとCookieをCLIの出力や失敗に含めない。
