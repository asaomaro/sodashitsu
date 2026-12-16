# Independent Final Review: 20261216-20261217-native-wayland-capture (`T10.03.wayland-capture`)

- **Reviewer**: Independent fresh-context reviewer (`07eaa610-38c6-4d50-851a-911ca2dd0cc7`)
- **Target**: `crates/desktop-assistant/src/screenshot.rs`, `crates/desktop-assistant/src/linux/screenshot_window.rs`, `scripts/smoke_desktop_wayland_screenshot.py`, `docs/desktop-assistant.md`, `docs/migration/{progress.json,progress.md}`, `.aidev/works/20261115-native-sodashitsu/tasks.md`, `.aidev/works/20261216-20261217-native-wayland-capture/*`
- **Binary SHA-256 (`target/release/soda-desktop-assistant`)**: `ae344a65835a47f84ca842bb829af17eda140866b7094aaf220d14114fa117f1`（一致確認）
- **Verdict**: **PASS (`FINDINGS: 0`)**

## Audit Summary
1. **Core validation (`screenshot.rs`)**: `DisplayBackend::{X11, Wayland}`・`linux_backend()`・`validate_dimensions()`・`validate_portal_response()`・`Error::{Cancelled, Denied}` すべて AC1/Design に整合。`file:///`・`file://localhost/` のみ許可し非 localhost authority・不正 `%`・NUL・非 UTF-8・相対パスを拒否。既存 X11 ロジック不変更、7/7 単体試験 PASS。
2. **Wayland portal UI integration (`screenshot_window.rs`)**: `Response` シグナル事前購読・厳密 `(sa{sv})` 引数構築（`Variant::tuple_from_iter`）・`PendingPortal` 単一クリーンアップ（`seq` 照合でタイムアウト／エラー／閉鎖レース防止）・`O_NOFOLLOW | O_NONBLOCK` + `is_file()` + `.take(32 MiB + 1)` + 8 KiB チャンク `PixbufLoader`（`size-prepared` で `set_size(1, 1)` 即時中断）+ 既存 `prepare_image()`・`CreateOnly` 保存すべて適切。
3. **Real-environment Wayland smoke (`smoke_desktop_wayland_screenshot.py`)**: 隔離 `dbus-run-session` + 実 `sway 1.9` headless（`GDK_BACKEND=wayland`, `GTK_USE_PORTAL=0`）+ 実 `grim` ポータル上で初期表示・権限拒否・取消・1280×720 実画素取得・プレビュー・破棄・再取得・`CreateOnly` 既存非上書き・PNG 保存・正常終了（exit 0）を AT-SPI で実駆動確認。
4. **Work docs & ledgers**: 負対照記録（`52e03514` `(sv)` ボックス化失敗 → `81aad167` `(sa{sv})` 修正）・`docs/desktop-assistant.md`・`progress.json`（既存 `note` 保持、`status: "accepted"`、`progressNote` 追記）・親 `tasks.md` すべて整合。

## Findings
- **Must / Should**: 0 件
- **Nit**: `scripts/smoke_desktop_screenshot.py`（`aidev smoke` 対象外）の旧 `wayland_case` は `scripts/smoke_desktop_wayland_screenshot.py` へ置き換わったため将来整理対象（非ブロッキング）。

FINDINGS: 0
