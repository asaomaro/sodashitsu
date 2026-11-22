# 検証 · Linux WaylandのWebView画像貼り付け

Sway 1.9、Waylandの実クリップボード、実GTK・WebKit、配布Vue、Rustの実PTYと管理HTTP・WebSocketで試した。試験時にはXvfbのX11選択も同時に用意し、実際にWaylandを選んだGTKに対して `wl-paste` だけが呼ばれたことをヘルパーとHTTPで確認した。

- AC1。通常窓のPNG・JPEG・GIF・WebPと16 MiBちょうどのPNG、専用窓のPNGを保存した。保存バイト、HTTPの画像POST、ペインとrun、同じ実PTYに届いたパス、前後のキーを照合した。
- AC2。端末以外にフォーカスを置いたときは取得を始めなかった。16 MiBを超えた読み取りと期限まで止めた読み取りからは、画像の生データ、保存ファイル、同じ実行の入力が出なかった。読み取り途中でログアウトした画面に画像が出ず、専用窓の閉鎖で実子を回収した。
- AC3。実WaylandとX11を同時に用意し、GTKが開いたWaylandの経路を観測した。X11と日本語入力、X11・Waylandのターミナル直接操作は既存の試験で確認した。

## 失敗の証跡

Waylandでボタンを有効にする修正が入る前の配布用WebViewバイナリを、同じ試験スクリプトで確認した。実GTKの画面からボタンが無効と判定された。

```text
$ /usr/bin/python3 scripts/smoke_desktop_webview_wayland.py target/release/soda target/release/soda-desktop-webview
    assert form[PASTE].get_state_set().contains(screen.atspi.StateType.SENSITIVE), "Wayland image action disabled"
AssertionError: Wayland image action disabled
```

## 別作業ツリーの起動確認

固定候補 `90c42db4` で実施した。Python依存とXvfb・Sway・wl-clipboard・wtypeの試験用配布場所を環境変数に指定した。

```text
$ ./scripts/smoke --desktop-webview-clipboard-wayland
ok real Sway and WebKit: correct backend, four image formats, 16 MiB limit, same-run terminal keys and paths
ok Wayland image reads require focus; expiry, document logout and GTK closure discard or reap the reader
$ PYTHONDONTWRITEBYTECODE=1 /usr/bin/python3 scripts/smoke_desktop_webview_clipboard.py "$CARGO_TARGET_DIR/release/soda" "$CARGO_TARGET_DIR/release/soda-desktop-webview"
ok WebKit saved all four X11 image formats and the exact 16 MiB limit byte-for-byte, with paths and normal keys in the same real PTY
$ PYTHONDONTWRITEBYTECODE=1 /usr/bin/python3 scripts/smoke_desktop_webview_ime.py "$CARGO_TARGET_DIR/release/soda" "$CARGO_TARGET_DIR/release/soda-desktop-webview"
ok real Fcitx5/Mozc preedit sent no PTY data and explicit commit sent 日本 once to the same run
$ PYTHONDONTWRITEBYTECODE=1 /usr/bin/python3 scripts/smoke_terminal_clipboard.py "$CARGO_TARGET_DIR/release/soda" --wayland
ok Linux Wayland clipboard: four real formats, ordered PTY paths, fallback, limits, switching and cancellation
$ PYTHONDONTWRITEBYTECODE=1 /usr/bin/python3 scripts/smoke_terminal_clipboard.py "$CARGO_TARGET_DIR/release/soda"
$ /home/asaomaro/.cargo/bin/cargo fmt -- --check && git diff --check HEAD
smoke: pass (exit 0, 6 本)
```
