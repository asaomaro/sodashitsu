# タスク計画: 選択 SSH 先での TUI/CLI 残る補助・管理機能とローカル専用境界（T9.04.remote）

## タスク
- [x] T1: `crates/tui/src/view/tab.rs` のリモート優先通知修正・単体試験と `docs/tui.md` 整合および `soda` ビルド
      AC: AC1
      対象: `crates/tui/src/view/tab.rs`, `docs/tui.md`
      検証: `rustfmt --edition 2024 --check crates/tui/src/view/tab.rs`, `CARGO_BUILD_JOBS=2 cargo test --release --locked -p sodashitsu-tui --lib remote`, `CARGO_BUILD_JOBS=2 cargo build --release --locked -p sodashitsu-server --bin soda`
- [x] T2: 実 OpenSSH＋実 `soda` TUI＋実 `sodactl` E2E スモークの実装と実行
      AC: AC1, AC2
      対象: `scripts/smoke_tui_remote_operations.py`
      検証: `python3 -m py_compile scripts/smoke_tui_remote_operations.py && timeout -k 5 180 /usr/bin/python3 scripts/smoke_tui_remote_operations.py` を実行し、`sodactl` 遠隔読取り・実 TUI リモート切替・遠隔スクロールバック＆Git・全ローカル専用ショートカット優先通知・ローカル復帰＆予約画面・正常終了＆残存 0 を確認する。
- [x] T3: 進捗台帳同期（`T9.04.remote` 受入）・標準スモーク・独立最終レビュー・マージ
      AC: AC3
      対象: `docs/migration/progress.json`, `docs/migration/progress.md`, `.aidev/works/20261115-native-sodashitsu/tasks.md`, `.aidev/works/20261215-native-tui-remote-operations/decisions.md`, `.aidev/works/20261215-native-tui-remote-operations/test-result.md`, `.aidev/works/20261215-native-tui-remote-operations/review.md`
      検証: `migration-progress.py --check --previous`, `env -u DISPLAY -u WAYLAND_DISPLAY ./scripts/aidev smoke`（17/17）, 独立最終レビュー（`FINDINGS: 0`）, `./scripts/aidev verify --strict` を通して `main` へマージ・push する。

## 変更箇所と検証の対応
| 変更箇所 | 壊れ得る利用操作 | 確認する試験 |
| --- | --- | --- |
| `crates/tui/src/view/tab.rs` | リモート選択時の `Ctrl+B b`/`Ctrl+B a` 優先通知とローカル時の通常起動 | `cargo test --release --locked -p sodashitsu-tui --lib remote`, `scripts/smoke_tui_remote_operations.py` |
| `docs/tui.md` | TUI SSH 接続先での提供範囲・ローカル専用境界記述 | 独立最終レビュー |
