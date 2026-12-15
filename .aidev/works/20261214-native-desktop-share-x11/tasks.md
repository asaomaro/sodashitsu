# タスク計画: Linux X11 実機デスクトップ共有・操作・クリップボード・権限境界（T8.16.share / interact / clipboard / boundary）

## タスク
- [x] T1: `linux-x11-helper.py`・サーバー `desktop_share` バックエンド選択・Web `"linux-x11"` 許可リスト実装と単体テスト・ビルド
      AC: AC1
      対象: `crates/server/assets/desktop/linux-x11-helper.py`, `crates/server/src/runtime/desktop_share.rs`, `crates/server/src/runtime/desktop_share/{worker.rs,helper.rs}`, `web/src/desktop-settings.ts`, `web/adopted/packages/protocol/src/{desktopNativePlatform.ts,desktop.ts}`, `web/adopted/packages/web/src/components/{RemoteDesktopWindow.vue,DesktopSettings.vue}`, `web/adopted/packages/client-core/src/desktop/DesktopSourceIdle.ts`
      検証: `python3 -m py_compile crates/server/assets/desktop/linux-x11-helper.py`、`cd web && npm run build && npm test`、`rustfmt --edition 2024 --check`、`CARGO_BUILD_JOBS=2 cargo test --release --locked -p sodashitsu-server --lib desktop_share`、および `CARGO_BUILD_JOBS=2 cargo build --release --locked -p sodashitsu-server --bin soda` を通す。
- [x] T2: 実 X11（Xvfb `:98`）＋XTest＋xclip＋実 Chromium Vue E2E スモークの実装と実行
      AC: AC1, AC2
      対象: `scripts/smoke_desktop_share_x11.py`
      検証: `python3 -m py_compile scripts/smoke_desktop_share_x11.py && env DISPLAY=:98 timeout -k 5 180 /usr/bin/python3 scripts/smoke_desktop_share_x11.py` を実行し、未認証 401・設定 CAS・実 JPEG フレーム・実 XTest 入力到達・実 X11 クリップボード往復・`enabled:false` 切断＆ヘルパー回収 0・`allowInput/allowClipboard:false` 境界・実 Chromium Vue 表示（`pageErrors == 0`）を確認する。
- [ ] T3: 進捗台帳同期・標準スモーク・独立最終レビュー・マージ
      AC: AC3
      対象: `docs/migration/progress.json`, `docs/migration/progress.md`, `.aidev/works/20261115-native-sodashitsu/tasks.md`, `.aidev/works/20261214-native-desktop-share-x11/{decisions,test-result,review}.md`
      検証: `T8.16.{share,interact,clipboard,boundary}`（`4/5`）のみ `accepted` 同期（`T8.16.audio` は `remaining` 維持）、`python3 scripts/migration-progress.py --check --previous <prev>`、`env -u DISPLAY -u WAYLAND_DISPLAY ./scripts/aidev smoke`（17/17）、独立最終レビュー（`FINDINGS: 0`）、`./scripts/aidev verify --strict` を通して `main` へマージ・push する。

## 変更箇所と検証の対応
| 変更箇所 | 壊れ得る利用操作 | 確認する試験 |
| --- | --- | --- |
| `crates/server/assets/desktop/linux-x11-helper.py`・`crates/server/src/runtime/desktop_share*` | X11/Portal 選択・プロトコル検証・JPEG 配信・XTest 入力・xclip クリップボード・権限変更切断 | `cargo test --release --locked -p sodashitsu-server --lib desktop_share`、`scripts/smoke_desktop_share_x11.py` |
| `web/src/desktop-settings.ts`・`web/adopted/...`・`web/dist` | Vue デスクトップ設定・リモートデスクトップ窓接続・既存 Web スモーク | `cd web && npm run build && npm test`、`aidev smoke`（17/17） |
| `docs/migration/progress.{json,md}`・親台帳 | `T8.16` 進捗集計（`4/5` 受入、`T8.16.audio` 残） | `migration-progress.py --check --previous`、`aidev verify --strict` |
