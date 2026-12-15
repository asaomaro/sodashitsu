# 検証結果: Linux X11 実機デスクトップ共有のシステム音声配信・停止（20261215-native-desktop-share-audio）

## 対象
- Work: `20261215-native-desktop-share-audio`
- Branch: `feature/native-desktop-share-audio`
- Base `main`: `ec9fc476`
- 対象マイルストーン: `T8.16.audio`（`1/5` → `T8.16` 全 5/5 完全受入）
- ビルド済みバイナリ: `target/release/soda`（SHA-256: `59b2dec5ab7ae40a382565ab7be155d029a9a17605e9b26af69fd7693c095975`）

## 1. 静的検査・単体試験・ビルド
- `python3 -m py_compile crates/server/assets/desktop/linux-x11-helper.py scripts/smoke_desktop_share_audio.py scripts/smoke_desktop_share_x11.py` → exit 0
- `rustfmt --edition 2024 --check`（変更対象全 `.rs`）→ exit 0
- `CARGO_BUILD_JOBS=2 cargo test --release --locked -p sodashitsu-protocol --all-features desktop_view` → 3/3 PASS（exit 0）
- `CARGO_BUILD_JOBS=2 cargo test --release --locked -p sodashitsu-server --lib desktop_share` → 21/21 PASS（exit 0）
- `cd web && npm run build`（`vue-tsc` + `vite build` + `build-display.mjs`）→ exit 0
- `cd web && env -u DISPLAY -u WAYLAND_DISPLAY npx vitest run candidate/native-desktop-port.test.ts` → 3/3 PASS（exit 0）
- `CARGO_BUILD_JOBS=2 cargo build --release --locked -p sodashitsu-server --bin soda` → exit 0

## 2. 実 PulseAudio（440Hz 実音）＋実 X11＋実 Chromium Vue 音声 E2E スモーク
- コマンド: `env DISPLAY=:98 PULSE_SERVER=unix:/mnt/wslg/PulseServer timeout -k 5 180 /usr/bin/python3 scripts/smoke_desktop_share_audio.py`
- 結果: exit 0
- 出力要約:
  ```json
  {
    "ok": true,
    "native_platform": "linux-x11",
    "sdau_packets": 5,
    "pcm_peak": 4096,
    "audio_stop_reaped": true,
    "disable_midstream_reaped": true,
    "allow_audio_false_rejected": true,
    "browser": {
      "ok": true,
      "pageErrors": 0,
      "audioCheckboxChecked": true,
      "chunksReceived": 4
    }
  }
  ```
- X11 既存共有・操作・クリップボード・権限境界非退行スモーク:
  - コマンド: `env DISPLAY=:98 timeout -k 5 180 /usr/bin/python3 scripts/smoke_desktop_share_x11.py` → exit 0
  - `{"ok": true, "native_platform": "linux-x11", "frame_size": [1280, 800], "jpeg_bytes": 27552, "xtest_typed": "hi", "clipboard_roundtrip": true, "disable_disconnected_and_reaped": true, "restricted_policy_enforced": true, "browser": {"ok": true, "pageErrors": 0, "nativePlatform": "linux-x11", "desktopSettingsRendered": true, "remoteDesktopBanner": "Linux / X11: OSの許可した通常画面を共有しています。色はフルカラー", "canvasDims": [1280, 800]}}`

## 3. 進捗台帳整合・標準スモーク
- `git show ec9fc476:docs/migration/progress.json > /tmp/prev-t816-audio.json && python3 scripts/migration-progress.py --check --previous /tmp/prev-t816-audio.json` → exit 0
  - `OK: 受入重み 62.24/67 (92.9%）、完全受入 48/67 (71.6%)。行内訳: 完全 48、部分 19、未受入 0。段階: 受入済み 191/225 件`
- `env -u DISPLAY -u WAYLAND_DISPLAY ./scripts/aidev smoke` → exit 0（全 17 本 PASS、所要 4m38s）
