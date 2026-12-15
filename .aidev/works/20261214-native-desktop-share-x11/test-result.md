# 検証結果: Linux X11 実機デスクトップ共有・操作・クリップボード・権限境界（20261214-native-desktop-share-x11）

## 対象
- Work: `20261214-native-desktop-share-x11`
- Branch: `feature/native-desktop-share-x11`
- Base `main`: `03566d55`
- 対象マイルストーン: `T8.16.share`, `T8.16.interact`, `T8.16.clipboard`, `T8.16.boundary`（`4/5`、`T8.16.audio` は `remaining` 維持）
- ビルド済みバイナリ: `target/release/soda`（SHA-256: `cd4479ca899c466940159fbae9a2443db14d1fc3d63510f9cf8967da0c6cb150`）

## 1. 静的検査・単体試験・ビルド
- `python3 -m py_compile crates/server/assets/desktop/linux-x11-helper.py scripts/smoke_desktop_share_x11.py` → exit 0
- `rustfmt --edition 2024 --check crates/server/src/runtime/desktop_share.rs crates/server/src/runtime/desktop_share/helper.rs crates/server/src/runtime/desktop_share/worker.rs` → exit 0
- `cd web && npm run build`（`vue-tsc` + `vite build`）→ exit 0
- `cd web && env -u DISPLAY -u WAYLAND_DISPLAY npx vitest run candidate/native-desktop-port.test.ts` → 3/3 PASS（exit 0）
- `CARGO_BUILD_JOBS=2 cargo test --release --locked -p sodashitsu-server --lib desktop_share` → 20/20 PASS（exit 0）
- `CARGO_BUILD_JOBS=2 cargo build --release --locked -p sodashitsu-server --bin soda` → exit 0

## 2. 実 X11（Xvfb `:98`）＋XTest＋xclip＋実 Chromium Vue E2E スモーク
- コマンド: `env DISPLAY=:98 timeout -k 5 180 /usr/bin/python3 scripts/smoke_desktop_share_x11.py`
- 結果: exit 0
- 出力要約:
  ```json
  {
    "ok": true,
    "native_platform": "linux-x11",
    "frame_size": [1280, 800],
    "jpeg_bytes": 27552,
    "xtest_typed": "hi",
    "clipboard_roundtrip": true,
    "disable_disconnected_and_reaped": true,
    "restricted_policy_enforced": true,
    "browser": {
      "ok": true,
      "pageErrors": 0,
      "nativePlatform": "linux-x11",
      "desktopSettingsRendered": true,
      "remoteDesktopBanner": "Linux / X11: OSの許可した通常画面を共有しています。色はフルカラー",
      "canvasDims": [1280, 800]
    }
  }
  ```
- 検証項目:
  - 未認証 HTTP リクエスト（`GET/POST /api/v1/desktop-settings`）および未認証 WS アップグレード（`GET /api/v1/desktop-share`）の 401 拒否
  - デスクトップ共有設定の CAS 更新（`enabled: true, allowInput: true, allowClipboard: true`）
  - 実 X11（Xvfb `:98` 1280x800）からの JPEG フレーム配信（27552 bytes）
  - 実 XTest（`libX11.so.6` + `libXtst.so.6`）経由のポインター移動・クリック・キー入力が GTK3 Entry に `"hi"` として到達
  - 実 `xclip` 経由の有界テキストクリップボード往復（`clipboard_roundtrip: true`、タイムアウト時回収付き）
  - `enabled: false` 設定変更時の視聴セッション強制切断とヘルパープロセス回収（残存 0）
  - `allowInput: false, allowClipboard: false` 設定時の `clipboard(read)` 拒否および `control(enabled=true)` 拒否（`restricted_policy_enforced: true`）
  - 実 Chromium での Vue 画面検証: SettingsDialog 内の `DesktopSettings`（`#settings-desktop-sharing`・`画面共有を許可`）表示、`ViewerTabBar` 経由で `RemoteDesktopWindow` 起動、`[data-native-platform]`（`Linux / X11`）確認、実 `<canvas>` フレーム描画（`1280x800`）、`pageErrors: 0`

## 3. 進捗台帳整合・標準スモーク
- `git show 03566d55:docs/migration/progress.json > /tmp/prev-t816.json && python3 scripts/migration-progress.py --check --previous /tmp/prev-t816.json` → exit 0
  - `OK: 受入重み 62.04/67 (92.6%）、完全受入 47/67 (70.1%)。行内訳: 完全 47、部分 20、未受入 0。段階: 受入済み 190/225 件`
- `env -u DISPLAY -u WAYLAND_DISPLAY ./scripts/aidev smoke` → exit 0（全 17 本 PASS、所要 4m39s）
