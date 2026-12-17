# Requirements: 20261217-20261217-native-wayland-webview-input (`T10.02.wayland-input`)

## Goal
`T10.02.wayland-input`（Linux の追加 Wayland 環境で IME と画像を使う：単一座席 Sway の画像を越える Wayland 環境・IME を確認）を受け入れるため、実バイナリ `target/release/soda` および `target/release/soda-desktop-webview`（`GdkWaylandDisplay` / WebKitGTK）を用いて以下を実環境検証し、不具合があれば修正する:
1. **Wayland WebView 日本語 IME + 画像貼り付け（Sway 1.9 headless + 実 `ibus` / `ibus-mozc`）**: `GDK_BACKEND=wayland`・`DISPLAY` 未設定・`GTK_IM_MODULE=ibus` 上で `soda-desktop-webview --url http://IP:PORT` を起動し、DOM 合成イベント（`compositionstart` / `compositionupdate` / `compositionend`）を観測しつつ、日本語変換中（preedit）に実 PTY へ未確定バイトが漏れず、確定時に `日本` が 1 回だけ実 PTY へ届き、続けて実 Wayland PNG 画像貼り付け・通常キー・正常終了（exit 0）が成立すること。
2. **非 Sway Wayland コンポジタ（`labwc 0.7.1` headless、`zwlr_data_control_manager_v1` 対応）での WebView 入力・画像貼り付け**: Sway 以外の実 Wayland コンポジタ `labwc 0.7.1`（`WLR_BACKENDS=headless`, `WLR_HEADLESS_OUTPUTS=1`, `GDK_BACKEND=wayland`, `DISPLAY` 未設定）上で `soda-desktop-webview --url http://IP:PORT` を起動し、ログイン・実 Wayland キー入力・実 Wayland PNG 画像貼り付け（`wl-copy --type image/png`）・通常終了（exit 0）・終了後 PTY 継続が成立すること。

## Acceptance Criteria
- [ ] AC1: (Wayland WebView 実日本語 IME + 画像貼り付け検証) `scripts/smoke_desktop_webview_wayland_input.py` の Part 1 において、隔離 `dbus-run-session` + 実 `sway 1.9` headless（`GDK_BACKEND=wayland`, `DISPLAY` 未設定）+ 実 `ibus-daemon`（`--xim` 無し）/ `mozc-jp` 上で `target/release/soda-desktop-webview --url ...` を起動し、以下をすべて確認すること:
  - 通常キーが実 PTY へ届くこと。
  - `mozc-jp` 有効化後の `nihon ` 変換中（preedit）に DOM `compositionstart` / `compositionupdate` が観測され、実 PTY へ未確定バイトが送られないこと。
  - Enter 確定で DOM `compositionend == "日本"` および実 PTY への `日本` 単一到達が観測されること。
  - 実 Wayland PNG 画像（`wl-copy --type image/png`）の貼り付け（「画像を貼り付け」ボタン）により画像が保存され、引用済みパスが同一 `(pane_id, run_id)` の実 PTY へ届き、ウィンドウ閉鎖（exit 0）後もペインが生存すること。
- [ ] AC2: (非 Sway Wayland コンポジタ `labwc 0.7.1` 検証) 同スクリプトの Part 2 において、隔離 `dbus-run-session` + 実 `labwc 0.7.1` headless（`WLR_BACKENDS=headless`, `WLR_HEADLESS_OUTPUTS=1`, `GDK_BACKEND=wayland`, `DISPLAY` 未設定）上で `target/release/soda-desktop-webview --url ...` を起動し、`wayland-info` 単一座席確認・ログイン・実 Wayland キー入力（`wtype`）・実 Wayland PNG 画像貼り付け（`wl-copy --type image/png` → 「画像を貼り付け」→ 保存バイト一致＋PTY パス到達）・ウィンドウ閉鎖（exit 0）・終了後 PTY 継続を確認すること。
- [ ] AC3: (不具合修正または既存実装妥当性確認) AC1/AC2 で実不具合が見つかった場合は `crates/desktop-assistant` / `crates/tui` を修正して再ビルド・再検証し、見つからない場合は固定バイナリ SHA-256 で再現確認する。
- [ ] AC4: (記録・台帳同期・独立レビュー・厳格検証) `docs/desktop-assistant.md`・`docs/migration/progress.json`/`progress.md`・親 `tasks.md`・本ワーク `test-result.md`/`review.md`/`decisions.md` を同期し、`migration-progress.py --check --previous`、`env -u DISPLAY -u WAYLAND_DISPLAY ./scripts/aidev smoke`、独立最終レビュー `FINDINGS: 0`、`./scripts/aidev verify --strict` を通過させて `main` へマージする。
