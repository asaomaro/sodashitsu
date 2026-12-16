# Requirements: 20261216-20261217-native-wayland-capture (`T10.03.wayland-capture`)

## Goal
`T10.03.wayland-capture`（Linux Wayland で画面取得する：権限・選択・確認・取消・保存）を受け入れるため、`soda-desktop-assistant screenshot`（`crates/desktop-assistant`）に XDG Desktop Portal (`org.freedesktop.portal.Screenshot`) 経由の Wayland 画面取得経路を実装し、既存の X11 取得を退行させずに、実 Wayland コンポジタ（Sway headless）上で権限拒否・取消・実画素取得・プレビュー確認・破棄・`CreateOnly` 原子保存・終了を検証する。

## Acceptance Criteria
- [x] AC1: (Wayland バックエンド判定とポータル応答検証) `crates/desktop-assistant/src/screenshot.rs` に `DisplayBackend::{X11, Wayland}`・`linux_backend()`・`Error::{Cancelled, Denied}`・`validate_portal_response()`・`validate_dimensions()` を実装し、単体試験で以下を検証すること:
  - `GdkX11Display` → `X11`、`GdkWaylandDisplay` → `Wayland`、その他 → `Error::Unsupported`。
  - XDG Portal `Response` コード `1` → `Error::Cancelled`、`2` → `Error::Denied`、`0` 以外 → `Error::Read`。
  - `0` 時の `uri` は `file://` 絶対パスのみ受理（パーセントデコード・UTF-8 検証・NUL/相対パス/非 `file://` 拒否）。
  - 画素寸法上限（1 辺 ≤ 8192 px、総画素 ≤ 16M px）および既存 X11 単体試験がすべて通過すること。
- [x] AC2: (Wayland XDG Desktop Portal 画面取得 UI 統合) `crates/desktop-assistant/src/linux/screenshot_window.rs` で `GdkWaylandDisplay` 時に `gtk::gio` のセッション D-Bus 経由で `org.freedesktop.portal.Screenshot.Screenshot("", {"handle_token", "interactive": true, "modal": true})` を非同期呼び出しし、以下を満たすこと:
  - 呼び出し前に `org.freedesktop.portal.Request::Response` シグナルを購読し、応答欠落・レースを防止する。
  - ウィンドウ閉鎖時は購読解除・進行中応答の破棄を行い、安全に終了する。
  - 取得ファイルは `O_NOFOLLOW` で通常ファイルかつ有界サイズ（≤ 32 MiB）のみ読み取り、`gdk_pixbuf` + `validate_dimensions()` + 既存 `prepare_image()`（PNG ≤ 8 MiB）を通して既存の GTK3 プレビュー・破棄・`CreateOnly` 原子保存へ接続する。
  - X11 経路（`GdkX11Display`）の挙動を一切変更・退行させない。
- [x] AC3: (実 Wayland スモーク検証) `scripts/smoke_desktop_wayland_screenshot.py` を実装し、隔離 `dbus-run-session` + 実 `sway 1.9` headless（`GDK_BACKEND=wayland`）+ `org.freedesktop.portal.Screenshot`（実画素取得時は実 `grim` がライブ Sway Wayland 出力を取得）上で `target/release/soda-desktop-assistant screenshot` を起動し、以下をすべて検証すること:
  - 権限拒否（response=2）時にエラー表示され、保存/破棄が無効のままでファイルが生成されないこと。
  - ユーザー取消（response=1）時に取消表示され、保存/破棄が無効のままでファイルが生成されないこと。
  - 実画素取得（response=0 + 実 `grim` PNG）後にプレビューが表示され、破棄→再取得→既存ファイル衝突時の非上書き拒否→新規パスへの `CreateOnly` 保存（有効 PNG バイト確認）→正常終了（exit 0）が成立すること。
- [x] AC4: (記録・台帳同期・独立レビュー・厳格検証) `docs/desktop-assistant.md`・`docs/migration/progress.json`/`progress.md`・親 `tasks.md`・本ワーク `test-result.md`/`review.md`/`decisions.md` を同期し、`migration-progress.py --check --previous`、`env -u DISPLAY -u WAYLAND_DISPLAY ./scripts/aidev smoke`、独立最終レビュー `FINDINGS: 0`、`./scripts/aidev verify --strict` を通過させて `main` へマージする。
