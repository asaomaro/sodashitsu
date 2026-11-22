# 事前調査 · Linux WebViewの画像ペースト

- 現行Vueの `web/src/components/TerminalPane.vue` は実入力中の画像を `inputClipboardImage` に渡す。`web/src/client.ts` は同じpane/run/接続とフォーカスの範囲を保持し、通常のHTTPで保存し、入力待ち行列にファイルパスを戻す。ファイル保存と入力順の既存処理を利用できる。
- 隔離X11で画像を保持した実クリップボードからWebKitGTKの通常Ctrl+V、Ctrl+Shift+Vを試したが画像を保存できなかった。WebKitの `navigator.permissions.query({name:"clipboard-read"})` はTypeErrorを返し、問い合わせだけを省いた試作では読み取りがNotAllowedError、貼り付けイベントはtext/plainのみだった。 [試行ログ](/tmp/soda-native-webview-clipboard-read-pilot.log)
- `crates/tui/src/clipboard.rs::read_image` はローカルのX11/Waylandから対応MIMEを2秒・16MiB以内で取得し、取消と子の回収を行う公開入口。現行TUIの実X11検証を再利用できる。
- WryのLinux向け `with_clipboard(true)` は `set_javascript_can_access_clipboard(true)` を指定する。この経路にはページへ広いローカルクリップボード権限を与える副作用がある。端末にだけ届く明示したネイティブ操作を検討する。
