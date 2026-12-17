# Tasks: 20261217-20261217-native-wayland-webview-input (`T10.02.wayland-input`)

- [x] **T1: 実 Wayland WebView（Sway + IBus/Mozc IME + 画像貼付、および非 Sway `labwc 0.7.1` + 入力 + 画像貼付）スモーク実装・実行（必要時修正）**
  - AC: AC1, AC2, AC3
  - 対象: `crates/tui/src/clipboard.rs`, `scripts/smoke_desktop_webview_wayland_input.py`（実 `labwc 0.7.1` で `wayland-info` の右寄せ `%2u` global id `name:  9` を `single_wayland_seat` が失敗する不具合を検出し修正・負対照回帰テスト追加）
  - 検証: `cargo test --release --locked -p sodashitsu-tui clipboard` 13/13 PASS（修正前負対照 FAIL 確認済み）および `python3 scripts/smoke_desktop_webview_wayland_input.py target/release/soda target/release/soda-desktop-webview` Part 1・Part 2 PASS（exit 0）
  - コミット & push

- [x] **T2: 記録・台帳同期・`aidev smoke`・独立最終レビュー・`main` マージ**
  - AC: AC4
  - 対象: `docs/desktop-assistant.md`, `docs/migration/progress.json`, `docs/migration/progress.md`, 親 `tasks.md`, 本ワーク `test-result.md`, `review.md`, `decisions.md`
  - 検証: `migration-progress.py --check --previous` PASS（`63.56/67 (94.9%), 204/225`）, `env -u DISPLAY -u WAYLAND_DISPLAY ./scripts/aidev smoke` 17/17 PASS, 独立最終レビュー Round 2 `FINDINGS: 0`, `./scripts/aidev verify --strict` PASS
  - コミット・push・`main` マージ・push
