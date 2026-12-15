# 判断記録: Linux X11 実機デスクトップ共有・操作・クリップボード・権限境界（20261214-native-desktop-share-x11）

## D1: Linux X11 バックエンド選択規則（Wayland Portal 非退行）
- **判断**: `WAYLAND_DISPLAY` が未設定かつ `DISPLAY` が設定されている場合のみ `linux-x11` を選択し、それ以外は既存の `linux-portal` を維持する。
- **理由**: 既存の Wayland xdg-desktop-portal 経路を一切壊さず、X11（Xvfb 含む）実機環境で追加の Portal デーモンなしに共有・操作・クリップボードを完結できる。

## D2: JPEG エンコードにシステム `GdkPixbuf` を採用
- **判断**: `crates/server/assets/desktop/linux-x11-helper.py` のフレーム取得・縮小・JPEG 符号化は、ユーザー site-packages（`PIL` 等）ではなくシステムの `gi.repository.{Gdk, GdkPixbuf}` を使用する。
- **理由**: `worker.rs` は隔離された空 `HOME` で `/usr/bin/python3` を起動するため、`~/.local/lib/python3.*` のパッケージは参照できない。システム標準の `/usr/lib/python3/dist-packages/gi` により隔離環境でも安定動作する。

## D3: 受け入れ範囲の分離（`T8.16.audio` は `remaining` 維持）
- **判断**: 本 work では `T8.16.share`・`T8.16.interact`・`T8.16.clipboard`・`T8.16.boundary`（`4/5`）のみを受入とし、`T8.16.audio` は別 work で `allowAudio` ポリシー・音声配信・停止まで実装・検証するまで `remaining` を維持する。
- **理由**: 音声共有は未実装であり、外観や部分実装のみで受入済みにしない方針を遵守する。
