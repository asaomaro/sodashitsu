# 構造設計 · Linuxの独立した操舵室WebView

`soda-desktop-webview` はLinux専用で、GTKにWryを組み込む単一の表示プロセス。起動引数から検証したローカルオリジンを、その窓にだけ保持する。Rustサーバが持つPTY、ワークスペース、認証の責務はサーバ側に残し、窓は配布Vueの通常のHTTP・WebSocketを利用する。

- アドレスの入口は既にTUIと通知が使う `management-client::loopback::Loopback` を再利用する。WebViewの後続のURLは、現在の一つのオリジンへの移動だけを許可する。
- GTKメインスレッドがウィンドウと閉じる操作を持つ。Wryハンドルはウィンドウ寿命まで保持する。閉じる操作が実行されたらウィジェットを破棄し、メインループとWebContextを終える。
- WebKitGTKは窓に付随するプロセスを生成する。通常終了の試験では起動したプロセスを列挙し、窓と子の停止を確かめる。Rustサーバの所有するPTYは別のクライアントから観測する。
- RustのネイティブAPIやCLIをWebページへ公開しない。Webセッションは一時WebContextに閉じ、明示的な通常ログイン手順を使う。
- WryとWebKitGTKの依存は専用バイナリのCargo機能に置く。通知・TUI・サーバの既存ビルド構成からその機能を参照しない。

[設計](design.md) [固定版と試作](research.md)
