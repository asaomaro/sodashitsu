# 調査 · 既存の画面選択とLinuxネイティブの入口

## A1 · 固定TypeScriptの画面取得

固定 `176b20258b2082fa92b70abebc07e08e3023caef` の `packages/desktop-assistant/src/captureLease.ts` は利用者に表示する画面候補を128件に収め、一覧では画素を返さない。選択と許可が同じウィンドウ・30秒・一回の要求で一致する場合だけ画面取得を開始する。キャンセル・閉鎖・時間切れで権限を破棄する。 `main.ts` のscreenshotアクションと `png.ts` は、許可を一回で消費し、8MiBまでのPNGを次の処理へ渡す。今回は同じ選択と寿命をネイティブウィンドウと一枚のローカルPNGに適用する。

## A2 · 現行Rust GTKと永続化

`crates/desktop-assistant/src/main.rs` と既存の `linux/portrait_window.rs` はGTKの独立コマンド、描画、終了を所有する。 `linux/settings_window.rs` と `preferences.rs` は保存の結果を待ち、原子的更新を行う既存例。 `crates/persist/src/atomic.rs` のcreate-onlyと親の照合を、明示的に選んだ絶対パスへの出力に利用できる。

固定GTK/GDK依存の `gdk::Display::monitor`、`gdk::Monitor::geometry`、`gdk::Window::pixbuf` はX11のモニターとルート窓から取得する。ルート窓への読取りはX11で確認する。Gtkの画像部品に縮小表示し、入力元やプレビューをWebViewへ公開する必要はない。

## A3 · 実機での再現方法

`scripts/smoke_desktop_webview.py` と `desktop_accessibility.py` の実X11・AT-SPIと物理入力を使う。既知の色のウィンドウをルート領域の異なる位置に置いて画像の寸法と画素を確認する。取得ボタンのある窓は一時的に隠してから読む。操作画面や既存ファイルの変更の有無を隔離ディレクトリと実画面で判定する。
