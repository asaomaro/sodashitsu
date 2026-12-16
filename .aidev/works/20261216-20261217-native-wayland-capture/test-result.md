# Test Result: 20261216-20261217-native-wayland-capture (`T10.03.wayland-capture`)

## 1. 対象バイナリ・コミット来歴

- **ブランチ**: `feature/native-wayland-capture`
- **T1 コミット**: `52e03514` (`crates/desktop-assistant/src/screenshot.rs`, `crates/desktop-assistant/src/linux/screenshot_window.rs`)
- **T2 コミット**: `81aad167` (`Variant::tuple_from_iter` `(sa{sv})` 修正 + `scripts/smoke_desktop_wayland_screenshot.py`)
- **検証バイナリ (`target/release/soda-desktop-assistant`)**: SHA-256 `ae344a65835a47f84ca842bb829af17eda140866b7094aaf220d14114fa117f1`

## 2. 検証結果

### 2.1 Rust 単体試験 (AC1)
- コマンド: `CARGO_BUILD_JOBS=2 cargo test --release --locked -p sodashitsu-desktop-assistant --features native-ui screenshot`
- 結果: **7 passed; 0 failed**（`linux_backend_and_portal_response_validation` を含む全 7 件 PASS）

### 2.2 負対照（修正前失敗 → 修正後通過）
- 修正前（`52e03514`、`("", options.end()).to_variant()` が D-Bus `(sv)` へボックス化）: `scripts/smoke_desktop_wayland_screenshot.py` の 2 回目（Cancelled）で D-Bus `InvalidArgs` → `Error::Denied` となり失敗を確認。
- 修正後（`81aad167`、`glib::Variant::tuple_from_iter(["".to_variant(), options.end()])` で厳密な `(sa{sv})` を送信）: 同一スモークで全 7 段階 PASS。

### 2.3 実 Wayland Sway headless + 実 `grim` ポータル GUI スモーク (AC2, AC3)
- コマンド: `PYTHONDONTWRITEBYTECODE=1 /usr/bin/python3 scripts/smoke_desktop_wayland_screenshot.py target/release/soda-desktop-assistant`
- 環境: 隔離 `dbus-run-session` + 実 `sway 1.9` headless（1280×720、`GDK_BACKEND=wayland`、`DISPLAY` 未設定、`GTK_USE_PORTAL=0`）+ `org.freedesktop.portal.Screenshot`（実画素取得時に実 `grim 1.4.0` を実行）+ AT-SPI 実 GUI 駆動
- 結果: **PASS (exit 0)**
  - `ok Wayland screenshot window opened on GdkWaylandDisplay with portal entry ready`
  - `ok Wayland portal permission denied handled cleanly without enabling save`
  - `ok Wayland portal user cancel handled cleanly without enabling save`
  - `ok real Sway+grim Wayland capture previewed and discarded cleanly`
  - `ok CreateOnly rejected existing destination without overwriting sentinel bytes`
  - `ok real Sway+grim 1280x720 Wayland screenshot saved via CreateOnly and PNG verified`
  - `ok Wayland screenshot window closed cleanly with exit 0`

### 2.4 `aidev smoke`・台帳整合 (AC4)
- `env -u DISPLAY -u WAYLAND_DISPLAY ./scripts/aidev smoke`: **PASS (`exit 0, 17 本`)**
- `python3 scripts/migration-progress.py --check --previous /tmp/prev-progress-wayland-capture.json`: **OK（受入重み 63.35/67 = 94.6%、完全受入 51/67 = 76.1%、受入段階 202/225 件）**
