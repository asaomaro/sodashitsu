# Decisions: 20261216-20261217-native-wayland-capture (`T10.03.wayland-capture`)

## D1. 新規クレート無しの `gtk::gio` D-Bus ポータル実装
- **決定**: `zbus` や `ashpd` 等の新規クレートを追加せず、`gtk = "0.18"` がすでに同梱する `gtk::gio::DBusConnection` および `glib::Variant` で `org.freedesktop.portal.Screenshot` を非同期呼び出しする。
- **理由**: `Cargo.lock` の依存増大・ビルド時間増を避けつつ、GTK メインループと自然に統合された単一クリーンアップ（`PendingPortal`）を実現できるため。

## D2. D-Bus `(sa{sv})` 引数構築と安全読取り境界
- **決定**: `glib::Variant::tuple_from_iter(["".to_variant(), options.end()])` で厳密な `(sa{sv})` シグネチャを生成し、ポータル返却ファイルは `O_NOFOLLOW | O_NONBLOCK` + `is_file()` + `.take(32 MiB + 1)` + 8 KiB チャンク `PixbufLoader`（`size-prepared` で `set_size(1, 1)` 即時中断）で読み込む。
- **理由**: 実 D-Bus 検証で検出した `(sv)` ボックス化不具合を解消し、symlink・FIFO ハング・TOCTOU 拡張・展開ボム OOM をすべて防ぐため。

## D3. 実 Wayland スモークの隔離構成
- **決定**: 隔離 `dbus-run-session` 上に `sway 1.9` headless（`GDK_BACKEND=wayland`, `DISPLAY` 未設定）と実 `grim 1.4.0` を実行する `org.freedesktop.portal.Screenshot` 試験ポータルを配置し、権限拒否・取消・1280×720 実画素取得・プレビュー・破棄・`CreateOnly` 非上書き・保存・終了を AT-SPI で実駆動する。
- **理由**: WSL2 ホストの D-Bus には `Screenshot` ポータルが存在しないため、ホスト設定を変更せずに実 Wayland コンポジタ実画素と XDG Portal 契約の全分岐を再現可能に検証するため。
