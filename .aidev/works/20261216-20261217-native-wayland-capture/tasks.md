# Tasks: 20261216-20261217-native-wayland-capture (`T10.03.wayland-capture`)

- [x] **T1: Wayland ポータル応答検証コアと GTK3/gio Wayland スクリーンショット実装・ビルド** (AC1, AC2)
  - 対象: `crates/desktop-assistant/src/screenshot.rs`, `crates/desktop-assistant/src/linux/screenshot_window.rs`, `target/release/soda-desktop-assistant`
  - 検証: `CARGO_BUILD_JOBS=2 cargo test --release --locked -p sodashitsu-desktop-assistant --features native-ui screenshot`（新旧単体試験全件 PASS）および `CARGO_BUILD_JOBS=2 cargo build --release --locked -p sodashitsu-desktop-assistant --features native-ui --bin soda-desktop-assistant`
  - コミット & push

- [x] **T2: 実 Wayland Sway headless + `grim` ポータルによる GUI スモーク実装・実行** (AC3)
  - 対象: `scripts/smoke_desktop_wayland_screenshot.py`
  - 検証: 隔離 `dbus-run-session` + 実 `sway 1.9` headless（`GDK_BACKEND=wayland`）+ 実 `grim` ポータルで権限拒否・取消・実画素取得・プレビュー・破棄・再取得・既存非上書き・`CreateOnly` 保存・正常終了（exit 0）を実バイナリ `target/release/soda-desktop-assistant screenshot` で確認
  - コミット & push

- [ ] **T3: 記録・台帳同期・`aidev smoke`・独立最終レビュー・`main` マージ** (AC4)
  - 対象: `docs/desktop-assistant.md`, `docs/migration/progress.json`, `docs/migration/progress.md`, 親 `tasks.md`, 本ワーク `test-result.md`, `review.md`, `decisions.md`
  - 検証: `migration-progress.py --check --previous`, `env -u DISPLAY -u WAYLAND_DISPLAY ./scripts/aidev smoke`, 独立最終レビュー `FINDINGS: 0`, `./scripts/aidev verify --strict`
  - コミット・push・`main` マージ・push
