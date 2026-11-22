# Linuxでエージェントの待機通知を見る

認証済みのローカル操舵室から、指定したワークスペースで入力を待っているエージェントをLinuxのネイティブウィンドウに表示します。行にはペインと現在の端末実行の短縮IDが出ます。「入力待ち 0件」は、現在の待機を取得して該当する行が無かった状態です。切断や認証の失敗時は接続状態を表示します。

LinuxでGTK 3の開発ライブラリを用意し、`cargo build --release --locked -p sodashitsu-desktop-assistant --features native-ui` でビルドします。実行先にはGTK 3の実行ライブラリが必要です。

ローカルサーバのURLとワークスペースUUIDを指定します。起動する環境には `soda_rust_session` の値を `SODA_SESSION` として渡してください。

```sh
soda-desktop-assistant notices --url http://127.0.0.1:4400 --workspace "$workspace_uuid"
```

通知ウィンドウを閉じると、このウィンドウの管理接続が終了します。接続先にもう一度ログインした場合は新しいセッションでウィンドウを開きます。
