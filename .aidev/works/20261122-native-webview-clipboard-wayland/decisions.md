# 決定記録 · Linux WaylandのWebView画像貼り付け

## D1。画像を取得する座席を一つに確定する

Waylandでは座席ごとにクリップボードがあり、`wl-paste` は `--seat` を省くと任意の座席を選ぶ。GTKで座席を一つに絞り、操作時に同じ表示ソケットへ接続した `wayland-info` で一つだけの名前とレジストリIDを得る。画像の形式とデータを同じ名前で読み、取得後も同じIDと名前を確認する。GTKの座席の追加・削除は進行中の読取りを停止する。一意に決められない構成は画像取得を拒む。Swayでは実際に `seat0` と追加の座席を登録し、それぞれの一覧を観測した。 [Wayland座席の仕様](https://wayland.freedesktop.org/docs/html/apa.html#protocol-spec-wl_seat) [wl-clipboard](https://github.com/bugaevc/wl-clipboard)
