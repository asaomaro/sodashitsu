# 調査 · Linux WaylandのWebView画像貼り付け

- 固定TypeScript版 `176b20258` の `packages/web/src/desktop/richClipboard.ts::readRichClipboard` 周辺は、ブラウザーのClipboard APIから画像を受け取る。端末側の `packages/web/src/term/ImagePaster.ts` は選択した端末へ結果を送る。Rust版のネイティブ窓では画像転送の開始と失効を配布Vueの現行コードが管理している。
- `crates/desktop-assistant/src/webview_main.rs::display` は、実GTKの型が `GdkX11Display` の場合にだけネイティブ画像ボタンを有効にする。`webview_clipboard.rs::Clipboard` はVueの受理後にワーカーを起動する。キャンセルと画像の渡し先は、同じ文書の転送IDでも照合する。
- `crates/tui/src/clipboard.rs::Source` は既存の `wl-paste --list-types` と `wl-paste --type` を使い、読み取り期限、4種のMIME、最大16 MiB、子の停止・回収を含む。TUIのWaylandとX11の選択は環境を元に判定する。 `scripts/smoke_terminal_clipboard.py::wayland` では隔離Swayで実データを確認した。
- GTK 3.24.41の `gdk_wayland_display_get_name` は環境のソケット名か `wayland-0` を返す。GDKが接続済みFDを使う場合、名前だけではその接続先を確認できない。名前のない接続をヘルパーで開き直さない。 [GTK 3.24.41](https://github.com/GNOME/gtk/blob/3.24.41/gdk/wayland/gdkdisplay-wayland.c)
- `wl-paste` の入出力とコンポジター差の範囲は既存ヘルパーのままにする。検証で使う仮想キーはSwayで `wtype` を使える。既存のSway、wl-clipboardと同様、試験用のパッケージを一時領域に展開した。 [wl-clipboard](https://github.com/bugaevc/wl-clipboard) [wtype](https://github.com/atx/wtype)

## 実装アンカー

- バックエンドごとの読み取りを指定する入口。 `crates/tui/src/clipboard.rs::read_x11_image` と `Source::command`。
- Wryのボタンと読取り。 `crates/desktop-assistant/src/webview_main.rs::display`、`webview_clipboard.rs::Clipboard::begin_read`。
- 実画面・端末の観測。 `scripts/smoke_desktop_webview_clipboard.py` と `scripts/smoke_terminal_clipboard.py::wayland`。X11専用の操作を使わず、対象のAT-SPIとWaylandの仮想キーを組み合わせる。

## 実装時の注意

両方の環境が利用できるときもGTKが開いた種類を選ぶ。WebViewやサーバーへ渡す形式、サイズ、画像読み取りの開始時点、文書からの失効とPTYの現在性を共有する。
