# Tasks: 20261216-20261217-native-tui-extra-linux (`T9.03.extra-linux`)

- [x] **T1: OS クリップボード書き込みヘルパー実装・単体試験・`target/release/soda` リビルド** (AC1)
  - 対象: `crates/tui/src/clipboard.rs`, `crates/tui/src/view/tab.rs`, `target/release/soda`
  - 検証: `CARGO_BUILD_JOBS=2 cargo test --release --locked -p sodashitsu-tui clipboard::` および `CARGO_BUILD_JOBS=2 cargo build --release --locked -p sodashitsu-server --bin soda`
  - コミット & push

- [x] **T2: 実 GTK VTE (`xclip`) および実 Wayland Sway headless + `foot` (`wl-copy`/`wl-paste`/Sixel) スモーク実装・実行** (AC2, AC3)
  - 対象: `scripts/smoke_terminal_extra_linux.py`
  - 検証: `scripts/smoke_terminal_extra_linux.py target/release/soda` で VTE スクロールバックコピー（`xclip`）、`foot` Wayland スクロールバックコピー（`wl-paste`）、`foot` Wayland PNG 貼り付け、Sixel 出力後の通常 PTY 継続、`stty -g` 復元を確認
  - コミット & push

- [x] **T3: 記録・台帳同期・`aidev smoke`・独立最終レビュー・`main` マージ** (AC4)
  - 対象: `docs/tui.md`, `docs/migration/progress.json`, `docs/migration/progress.md`, 親 `tasks.md`, 本ワーク `test-result.md`, `review.md`, `decisions.md`
  - 検証: `migration-progress.py --check --previous`, `env -u DISPLAY -u WAYLAND_DISPLAY ./scripts/aidev smoke`, 独立最終レビュー `FINDINGS: 0`, `./scripts/aidev verify --strict`
  - コミット・push・`main` マージ・push
