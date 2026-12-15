# タスク計画: 対象となる追加の通知配信を受け取る（T8.17.additional-delivery）

## タスク
- [x] T1: TUI 外側端末通知配信（`crates/tui/src/notify.rs`・`tab.rs`・`docs/tui.md`）の実装・単体試験・`soda` ビルド
      AC: AC1
      対象: `crates/tui/src/notify.rs`, `crates/tui/src/lib.rs`, `crates/tui/src/connection/tab.rs`, `crates/tui/src/view/tab.rs`, `docs/tui.md`
      検証: `rustfmt --edition 2024 --check <変更 .rs>`, `CARGO_BUILD_JOBS=2 cargo test --release --locked -p sodashitsu-tui --lib notify`, `CARGO_BUILD_JOBS=2 cargo build --release --locked -p sodashitsu-server --bin soda`
- [x] T2: 実 `soda` TUI 外側 PTY＋実 Chromium Web Audio `ToneSound` E2E スモークの実装と実行
      AC: AC1, AC2
      対象: `scripts/smoke_additional_notification_delivery.py`
      検証: `python3 -m py_compile scripts/smoke_additional_notification_delivery.py && env -u DISPLAY -u WAYLAND_DISPLAY timeout -k 5 180 /usr/bin/python3 scripts/smoke_additional_notification_delivery.py`
- [x] T3: 進捗台帳同期（`T8.17.additional-delivery` 受入・`T8.17` 完全受入 9/9）・標準スモーク・独立最終レビュー・マージ
      AC: AC3
      対象: `docs/migration/progress.json`, `docs/migration/progress.md`, `.aidev/works/20261115-native-sodashitsu/tasks.md`, `.aidev/works/20261215-native-additional-notification-delivery/{decisions.md,test-result.md,review.md}`
      検証: `migration-progress.py --check --previous`, `env -u DISPLAY -u WAYLAND_DISPLAY ./scripts/aidev smoke`（17/17）, 独立最終レビュー（`FINDINGS: 0`）, `./scripts/aidev verify --strict`

## 変更箇所と検証の対応
| 変更箇所 | 壊れ得る利用操作 | 確認する試験 |
| --- | --- | --- |
| `crates/tui/src/notify.rs`, `view/tab.rs`, `connection/tab.rs` | TUI 外側端末通知（OSC 9/99/777/BEL・tmux・制御文字除去・初回ベースライン・同ペイン抑止・機器切替リセット） | `cargo test --release --locked -p sodashitsu-tui --lib notify`, `scripts/smoke_additional_notification_delivery.py` |
| 採用版 Vue `ToneSound`（既採用実装の E2E 検証） | ブラウザー設定の通知音入／切と完了時 Web Audio 再生 | `scripts/smoke_additional_notification_delivery.py`, `aidev smoke` (17/17) |
