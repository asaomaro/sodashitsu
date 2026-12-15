# タスク計画: 別機器の残るワークスペース・グラフ・予約・リモートデスクトップ導線（T13.03.remote-operations）

## タスク
- [x] T1: `bridge/dispatch.rs`・`http/terminal_launch.rs` の遠隔 `POST /api/v1/terminal-launch` 対応と `ScheduleView.vue` のローカル専用境界表示の実装・単体試験・ビルド
      AC: AC1, AC2
      対象: `crates/server/src/runtime/bridge/dispatch.rs`, `crates/server/src/runtime/http/terminal_launch.rs`, `web/src/client.ts`, `web/src/machine-scope.ts`, `web/adopted/packages/web/src/schedule/ScheduleView.vue`, `web/dist/`
      検証: `rustfmt --edition 2024 --check crates/server/src/runtime/bridge/dispatch.rs crates/server/src/runtime/http/terminal_launch.rs`, `cd web && npm run build`, `CARGO_BUILD_JOBS=2 cargo test --release --locked -p sodashitsu-server --lib bridge::dispatch`, `CARGO_BUILD_JOBS=2 cargo test --release --locked -p sodashitsu-server --lib http::terminal_launch`, `CARGO_BUILD_JOBS=2 cargo build --release --locked -p sodashitsu-server --bin soda`
- [x] T2: 実 OpenSSH（A → ssh → bridge → B）＋実 Xvfb `:98`＋実 Chromium 採用済み Vue E2E スモークの実装と実行
      AC: AC1, AC2
      対象: `scripts/smoke_web_remote_operations.py`
      検証: `python3 -m py_compile scripts/smoke_web_remote_operations.py && env DISPLAY=:98 timeout -k 5 180 /usr/bin/python3 scripts/smoke_web_remote_operations.py` を通し、遠隔ワークスペース・タブ・ペイン作成・実 B PTY 入出力・遠隔リモートデスクトップ表示＆切断回収・グラフ・予約ローカル専用境界・`pageErrors == 0` を確認する。
- [ ] T3: 進捗台帳同期（`T13.03` 12/12 完全受入）・標準スモーク・独立最終レビュー・マージ
      AC: AC3
      対象: `docs/migration/progress.json`, `docs/migration/progress.md`, `.aidev/works/20261115-native-sodashitsu/tasks.md`, `.aidev/works/20261215-native-web-remote-operations/decisions.md`, `.aidev/works/20261215-native-web-remote-operations/test-result.md`, `.aidev/works/20261215-native-web-remote-operations/review.md`
      検証: `migration-progress.py --check --previous`, `env -u DISPLAY -u WAYLAND_DISPLAY ./scripts/aidev smoke`（17/17）, 独立最終レビュー（`FINDINGS: 0`）, `./scripts/aidev verify --strict` を通して `main` へマージ・push する。

## 変更箇所と検証の対応
| 変更箇所 | 壊れ得る利用操作 | 確認する試験 |
| --- | --- | --- |
| `crates/server/src/runtime/bridge/dispatch.rs`, `crates/server/src/runtime/http/terminal_launch.rs` | SSH 経由の遠隔ワークスペース/タブ/ペイン作成・ローカル Cookie 境界・非許可ルート遮断 | `cargo test --release --locked -p sodashitsu-server --lib bridge::dispatch`, `cargo test --release --locked -p sodashitsu-server --lib http::terminal_launch`, `scripts/smoke_web_remote_operations.py` |
| `web/adopted/packages/web/src/schedule/ScheduleView.vue`, `web/dist/` | 別機器選択時の予約境界案内・ローカル復帰時の予約操作 | `cd web && npm run build`, `scripts/smoke_web_remote_operations.py`, `aidev smoke`（17/17） |
