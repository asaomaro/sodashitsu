# Design: 20261217-20261217-native-wayland-webview-input (`T10.02.wayland-input`)

## 1. 検証対象バイナリと隔離 Wayland 環境 (AC1, AC2, AC3)
- **バイナリ**: `target/release/soda` および `target/release/soda-desktop-webview`（引数 `--url http://127.0.0.1:<port>`、`GdkWaylandDisplay`・WebKitGTK `input_method.set_enable_preedit(true)`・`wayland-info` 単一座席検査＋`wl-paste` 画像読取り）。
- **ツール群**: `/tmp/soda-wayland-tools` の Ubuntu 公式 `sway 1.9`・`labwc 0.7.1`（`wlr_data_control_manager_v1_create` 保有確認済み）・`wtype 0.4`・`wl-copy`/`wl-paste 2.2.1`・`wayland-info 1.2.0`（`LD_LIBRARY_PATH` 経由で隔離展開済み `libwlroots.so.12` 等を解決）、およびシステム導入済み `ibus 1.5.29` + `ibus-mozc`。
- **隔離条件**: `dbus-run-session` でセッションバスを隔離し、`DISPLAY`・`WSL_*`・`SODA_*`・`SSH_*` をすべて除去、`GDK_BACKEND=wayland`・`GTK_A11Y=atspi`・`WLR_BACKENDS=headless`・`WLR_HEADLESS_OUTPUTS=1`・`WLR_LIBINPUT_NO_DEVICES=1`・`WLR_RENDERER=pixman` で X11 へのフォールバックを構造的に不可能にする。

## 2. Part 1: Sway 1.9 headless + 実 IBus/Mozc + Wayland WebView (AC1)
- 隔離 `HOME`/`XDG_CONFIG_HOME` 配下に `mozc/ibus_config.textproto`（`engines { name: "mozc-jp" ... } active_on_launch: true`）を配置し、`DISPLAY` 未設定のまま `ibus-daemon --replace --cache=none --panel=disable`（`--xim` 無し）を起動する。
- `smoke_desktop_webview_ime.py` の `OBSERVE` スクリプトを `observe_vue` 経由で注入し、`.xterm-helper-textarea` 上の trusted な `compositionstart` / `compositionupdate` / `compositionend` イベントを HTTP トレースで観測する。
- `GDK_BACKEND=wayland`・`GTK_IM_MODULE=ibus`・`DISPLAY` 未設定で `soda-desktop-webview --url <proxy_url>` を起動し、AT-SPI でトークン入力・ログインし、端末ペインへフォーカスを置く。
- 1. `ibus engine xkb:us::eng` → `wtype a` → 実 PTY へ `b"a"` 到達を確認。
- 2. `ibus engine mozc-jp` → `wtype "nihon "` → `compositionstart` および非空 `compositionupdate` が観測され、実 PTY に未確定バイトが一切届かないこと（`received == b"a"`）を確認。
- 3. `wtype -k Return` → `compositionend == "日本"` および実 PTY へ `b"a" + "日本".encode()` が 1 回だけ届くことを確認。
- 4. `ibus engine xkb:us::eng` → `wl-copy --type image/png` へ PNG を格納し、AT-SPI で `"画像を貼り付け"` ボタン（`webview_main.rs:316`）を実行 → 保存 PNG のバイト一致と引用済みパスの実 PTY 到達を確認。
- 5. `wtype z` が実 PTY へ続き、AT-SPI でウィンドウ閉鎖（exit 0）後、WebSocket 経由の `POST` が同一ペインへ届くことを確認。

## 3. Part 2: 非 Sway Wayland コンポジタ `labwc 0.7.1` headless + Wayland WebView (AC2)
- 隔離設定ディレクトリ（`rc.xml`・`XDG_RUNTIME_DIR=<tmp>`）で `labwc -C <cfg_dir>`（`WLR_BACKENDS=headless`, `WLR_HEADLESS_OUTPUTS=1`, `WLR_LIBINPUT_NO_DEVICES=1`, `WLR_RENDERER=pixman`）を起動し、生成された `wayland-*` ソケットと `wayland-info` による単一座席 `seat0` を確認する。
- `env -u DISPLAY`・`GDK_BACKEND=wayland`・`WAYLAND_DISPLAY=<sock>` で `soda-desktop-webview --url <url>` を直接起動し、その子プロセス PID を AT-SPI `screen.observe(child.pid, ...)` で監視する。
- AT-SPI でログイン完了・端末表示を確認し、`wtype "k"` で実 Wayland 入力が実 PTY へ届くことを確認。
- `wl-copy --type image/png` へ PNG を格納し、AT-SPI で `"画像を貼り付け"` を実行 → 保存 PNG のバイト一致と実 PTY へのパス到達を確認。
- ウィンドウ閉鎖により `soda-desktop-webview` が終了コード 0 で終了し、終了後も WebSocket 経由で同一ペインが生存することを確認。

## 4. 記録・台帳同期・統合 (AC4)
- `docs/desktop-assistant.md`、`docs/migration/progress.json`（`T10.02.wayland-input` → `accepted`、`note` 不変更、`progressNote` 追記）、`docs/migration/progress.md`、親 `tasks.md` を同期。
- `env -u DISPLAY -u WAYLAND_DISPLAY ./scripts/aidev smoke` + 独立最終レビュー `FINDINGS: 0` + `./scripts/aidev verify --strict` 通過後、`main` マージ & push。
