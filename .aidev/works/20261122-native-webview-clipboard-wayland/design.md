# 設計 · Linux WaylandのWebView画像貼り付け

## 動作

WebViewのGTK窓から実際の表示バックエンドを取得する。X11は現在の読み取りを使い、通常のソケットで接続したWaylandは既存のTUIと同じ `wl-paste` の読み取りを指定する。GTK初期化前に接続済みの `WAYLAND_SOCKET` が指定されていた場合、そのWayland窓のボタンは無効にする。取得に使える独立接続を推測しない。（AC1、AC3）

既存の `Clipboard` がVueでの受理を待ってから単一の読取りを開始する。通常窓、エージェント専用窓で同じ処理を使う。画像の選択、期限、上限、子の終了は現在のRust読取部品で管理する。返すデータは今までと同じ転送IDと現行端末の検証に通し、文書やペインの変更で失効させる。（AC1、AC2）

## 依拠する既存の事実

- GTKのバックエンド判定は `crates/desktop-assistant/src/webview_main.rs::display` の画像ボタンで使っている。
- RustのWayland取得のコマンドと制限は `crates/tui/src/clipboard.rs::Source::command` と `read_selection`。
- VueとRustの転送IDは `crates/desktop-assistant/src/webview_clipboard.rs::Clipboard` と `web/src/clipboard-image.ts`。固定のWebViewでの実PTY試験は `scripts/smoke_desktop_webview_clipboard.py`。
- 表示サーバー選択と接続済みFDの制限は [調査](research.md) のGTKソースを参照。

## 検証

- AC1。実Swayの選択領域の4形式を通常WebViewで保存し、バイトと実PTYのパスを確認する。専用窓でも実キーと画像を同じrunに送る。
- AC2。端末以外のフォーカスと、期限付きの保留を実画面から観測する。途中で実行または文書が失効した場合の破棄、窓を閉じた際の子の終了、上限を確認する。
- AC3。Waylandの窓にX11も指定して、Waylandの実データと使用コマンドを照合する。X11画像、TUIの両環境、日本語IMEの既存試験を回す。
