# Linuxでエージェントの待機通知を見る

認証済みのローカル操舵室から、指定したワークスペースで入力を待っているエージェントをLinuxのネイティブウィンドウに表示します。行にはペインと現在の端末実行の短縮IDが出ます。「入力待ち 0件」は、現在の待機を取得して該当する行が無かった状態です。切断や認証の失敗時は接続状態を表示します。

LinuxでGTK 3の開発ライブラリを用意し、`cargo build --release --locked -p sodashitsu-desktop-assistant --features native-ui` でビルドします。実行先にはGTK 3の実行ライブラリが必要です。

ローカルサーバのURLとワークスペースUUIDを指定します。起動する環境には `soda_rust_session` の値を `SODA_SESSION` として渡してください。

```sh
soda-desktop-assistant notices --url http://127.0.0.1:4400 --workspace "$workspace_uuid"
```

通知ウィンドウを閉じると、このウィンドウの管理接続が終了します。接続先にもう一度ログインした場合は新しいセッションでウィンドウを開きます。

操舵室のWeb通知で「先送り」した待機は、同じペインと実行が継続している間は「先送り」に表示されます。「対応済み」にすると通知の一覧から消えます。新しい入力待ちは、その時点の待機として表示します。

## 操舵室を独立したWebViewで開く

Linuxでは、GTK 3とWebKitGTK 4.1の開発ライブラリを用意してWebView専用バイナリをビルドできます。実行先にも対応する実行ライブラリが必要です。

```sh
cargo build --release --locked -p sodashitsu-desktop-assistant \
  --features native-webview --bin soda-desktop-webview
soda-desktop-webview --url http://127.0.0.1:4400
```

サーバのアドレスにはこのPCの数値ループバックとポートを指定します。WebViewの中では通常の操舵室のログインと端末を使います。「閉じる」でWebViewを終了しても、サーバと実行中の端末は継続します。窓の認証セッションはその窓に保存されるため、開き直したときはログインしてください。

ローカルのLinux X11セッションで画像を貼り付けるには、`xclip` を用意し、操作したい端末をクリックしてから窓の「画像を貼り付け」を押します。対応形式はPNG・JPEG・GIF・WebPで、上限は16 MiBです。画像をサーバに保存し、そのファイルパスを元の端末実行へ入力します。取得には最大2秒を使い、取得中に対象の端末・接続・画面が切り替われば結果は破棄されます。通常の端末キーはそのまま使えます。
