# 事前調査 · Linuxで必要なときに操舵室のWebViewを開く

- 固定TypeScript版 `176b20258b2082fa92b70abebc07e08e3023caef` の `packages/desktop-assistant/src/main.ts::openPanel` は通常のデスクトップ画面と操舵室WebContentsを独立させる。操舵室の内容へネイティブのpreload権限を付けず、同じオリジンに移動を制限し、閉じた窓のWebContentsを回収する。
- Rust版は `crates/management-client/src/loopback.rs` の現行ループバックアドレス検査、通常認証、`web/src` のVueと端末を持つ。既存ネイティブ通知ではGTKをLinuxの専用バイナリに閉じ込めている。
- 実行環境にGTK 3.24.41、WebKitGTK 2.52.6とXvfbがある。ローカルCargoキャッシュのWry 0.57.2の `WebViewBuilderExtUnix::build_gtk` はGTKのコンテナーに、`with_incognito` は一時セッションを指定できる。ナビゲーションと新規ウィンドウのポリシーを独立して設定する。
- 一時CargoパッケージからWry/WebKitGTKを起動した。隔離X11でローカルHTTPページをAT-SPIから読み取れ、ウィンドウの「閉じる」でWebViewとWebKitネットワーク・描画子の終了を確認した。実行ログは `/tmp/soda-native-gtk-webview-pilot-observed.log`。
