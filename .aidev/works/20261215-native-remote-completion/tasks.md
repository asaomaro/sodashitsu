# タスク計画: 遠隔機器の完了を見返す（T8.17.remote-completion）

## タスク
- [x] T1: サーバー SSH ブリッジ経路と採用版 Vue の遠隔完了対応・単体試験・`web/dist`＋`soda` ビルド
      AC: AC1
      対象: `crates/server/src/runtime/panes/hub.rs`, `crates/server/src/runtime/panes/notifications.rs`, `crates/server/src/runtime/ws/notifications.rs`, `web/adopted/packages/web/src/native-main.ts`, `web/adopted/packages/web/src/notify/NotificationController.ts`, `web/dist/`
      検証: `rustfmt --edition 2024 --check <変更 .rs>`, `CARGO_BUILD_JOBS=2 cargo test --release --locked -p sodashitsu-server --lib notification`, `npm --prefix web test`, `npm --prefix web run build`, `CARGO_BUILD_JOBS=2 cargo build --release --locked -p sodashitsu-server --bin soda`
- [x] T2: 実 OpenSSH A→B＋実 Chromium 採用版 Vue 遠隔完了 E2E スモークの実装と実行
      AC: AC1, AC2
      対象: `scripts/smoke_remote_completion.py`
      検証: `python3 -m py_compile scripts/smoke_remote_completion.py && env -u DISPLAY -u WAYLAND_DISPLAY timeout -k 5 180 /usr/bin/python3 scripts/smoke_remote_completion.py`
- [x] T3: 進捗台帳同期（`T8.17.remote-completion` 受入）・標準スモーク・独立最終レビュー・マージ
      AC: AC3
      対象: `docs/migration/progress.json`, `docs/migration/progress.md`, `.aidev/works/20261115-native-sodashitsu/tasks.md`, `.aidev/works/20261215-native-remote-completion/{decisions.md,test-result.md,review.md}`
      検証: `migration-progress.py --check --previous`, `env -u DISPLAY -u WAYLAND_DISPLAY ./scripts/aidev smoke`（17/17）, 独立最終レビュー（`FINDINGS: 0`）, `./scripts/aidev verify --strict`

## 変更箇所と検証の対応
| 変更箇所 | 壊れ得る利用操作 | 確認する試験 |
| --- | --- | --- |
| `crates/server/src/runtime/panes/{hub.rs,notifications.rs}`, `ws/notifications.rs` | ローカル・遠隔の `notification_lookup` / `live_notice_lookup` / `state` / `subscribe` / `changed` と完了物理証明・ローカル専用 inbox 拒否 | `cargo test --release --locked -p sodashitsu-server --lib notification`, `scripts/smoke_remote_completion.py`, `scripts/smoke_claude_completion.py` |
| `web/adopted/packages/web/src/{native-main.ts,notify/NotificationController.ts}` | ローカル・遠隔の通知購読・履歴・移動操作・機器切替リセット | `npm --prefix web test`, `scripts/smoke_remote_completion.py`, `aidev smoke` (17/17) |
