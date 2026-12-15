# タスク計画: Linux X11 実機デスクトップ共有のシステム音声配信・停止（T8.16.audio）

## タスク
- [x] T1: プロトコル・サーバー `desktop_share`・`linux-x11-helper.py`・Web UI の音声共有・停止実装と単体試験・ビルド
      AC: AC1
      対象: `crates/protocol/src/desktop_view.rs`, `crates/server/src/runtime/desktop_share.rs`, `crates/server/src/runtime/desktop_share/session.rs`, `crates/server/src/runtime/desktop_share/helper.rs`, `crates/server/src/runtime/desktop_share/worker.rs`, `crates/server/assets/desktop/linux-x11-helper.py`, `web/src/desktop-settings.ts`, `web/candidate/native-desktop-port.ts`, `web/adopted/packages/web/src/components/DesktopSettings.vue`, `web/adopted/packages/web/src/components/RemoteDesktopWindow.vue`, `web/dist/`
      検証: `cargo test --release --locked -p sodashitsu-protocol --all-features desktop_view`, `cargo test --release --locked -p sodashitsu-server --lib desktop_share`, `cd web && npm run build`, `python3 -m py_compile`, `cargo build --release --locked -p sodashitsu-server --bin soda`
- [x] T2: 実 PulseAudio（440Hz 実音）＋実 X11＋実 Chromium Vue 音声 E2E スモークの実装と実行
      AC: AC1, AC2
      対象: `scripts/smoke_desktop_share_audio.py`
      検証: `env DISPLAY=:98 PULSE_SERVER=unix:/mnt/wslg/PulseServer timeout -k 5 180 /usr/bin/python3 scripts/smoke_desktop_share_audio.py` で非無音 `"SDAU"` PCM 配信、`audio_control(false)` 停止＆残存 `ffmpeg == 0`、配信中 `enabled:false` 切断＆残存 `ffmpeg == 0`・`linux-x11-helper.py == 0`、WS `stop`/切断回収、`allowAudio: false` 拒否、実 Chromium Vue（`pageErrors == 0`）を確認する。
- [x] T3: 進捗台帳同期（`T8.16` 5/5 完全受入）・標準スモーク・独立最終レビュー・マージ
      AC: AC3
      対象: `docs/migration/progress.json`, `docs/migration/progress.md`, `.aidev/works/20261115-native-sodashitsu/tasks.md`, `.aidev/works/20261215-native-desktop-share-audio/decisions.md`, `.aidev/works/20261215-native-desktop-share-audio/test-result.md`, `.aidev/works/20261215-native-desktop-share-audio/review.md`
      検証: `migration-progress.py --check --previous`, `env -u DISPLAY -u WAYLAND_DISPLAY ./scripts/aidev smoke`（17/17）, 独立最終レビュー（`FINDINGS: 0`）, `./scripts/aidev verify --strict` を通して `main` へマージ・push する。

## 変更箇所と検証の対応
| 変更箇所 | 壊れ得る利用操作 | 確認する試験 |
| --- | --- | --- |
| `crates/protocol/src/desktop_view.rs` | `Policy`/`SetPolicy` 互換、`audio_control`、`"SDAU"` パケット不変条件 | `cargo test --release --locked -p sodashitsu-protocol --all-features desktop_view` |
| `crates/server/src/runtime/desktop_share.rs`, `crates/server/src/runtime/desktop_share/session.rs`, `crates/server/src/runtime/desktop_share/helper.rs`, `crates/server/src/runtime/desktop_share/worker.rs`, `crates/server/assets/desktop/linux-x11-helper.py` | X11/Portal 映像共有・権限境界・音声開始/停止・`ffmpeg`/ヘルパー回収 | `cargo test --release --locked -p sodashitsu-server --lib desktop_share`, `scripts/smoke_desktop_share_audio.py`, `scripts/smoke_desktop_share_x11.py` |
| `web/src/desktop-settings.ts`, `web/candidate/native-desktop-port.ts`, `web/adopted/packages/web/src/components/DesktopSettings.vue`, `web/adopted/packages/web/src/components/RemoteDesktopWindow.vue` | Vue デスクトップ設定・リモートデスクトップ窓・既存 Web 機能 | `cd web && npm run build`, `aidev smoke`（17/17） |
