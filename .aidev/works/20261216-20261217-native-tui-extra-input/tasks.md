# Tasks: 20261216-20261217-native-tui-extra-input (`T9.02.extra-input`)

- [x] **T1: Kitty keyboard protocol 拡張デコード実装と単体試験・`soda` リビルド** (AC1)
  - 対象: `crates/tui/src/input/extended.rs`, `crates/tui/src/input.rs`, `target/release/soda`
  - 検証: `CARGO_BUILD_JOBS=2 cargo test --release --locked -p sodashitsu-tui input::`（`CSI u` サブパラメータ・`:1/:2/:3`・空修飾子・shifted key・associated text・CapsLock/NumLock 除去と `HYPER`/`META_KITTY` 保持・機能キー `:event_type` と無修飾 `P..=S` SS3・オーバーレイ `local` ルーティング・既存 XTerm `modifyOtherKeys` 回帰）および `CARGO_BUILD_JOBS=2 cargo build --release --locked -p sodashitsu-server --bin soda`
  - コミット & push

- [ ] **T2: 実 IBus/Mozc + GTK VTE スモークおよび実 Wayland (`sway` + `foot` + `wtype` + Kitty `CSI > 3 u`) スモーク実装・実行** (AC1, AC2, AC3)
  - 対象: `scripts/smoke_terminal_ibus_ime.py`, `scripts/smoke_terminal_wayland_input.py`
  - 検証: 隔離 `Xvfb` + `ibus`/`ibus-mozc` + GTK VTE 上の `target/release/soda tui` で preedit 漏洩ゼロ・確定 1 回・`stty -g` 端末復元を確認、隔離 `sway` headless + `foot`（`CSI > 3 u` 有効化）+ `wtype` 上の `target/release/soda tui` で実 Wayland 端末入力・実 Kitty press/release 抑止・日本語入力・`stty -g` 端末復元を確認
  - コミット & push

- [ ] **T3: 記録・台帳同期・`aidev smoke`・独立最終レビュー・`main` マージ** (AC4)
  - 対象: `docs/tui.md`, `docs/migration/progress.json`, `docs/migration/progress.md`, 親 `tasks.md`, 本ワーク `test-result.md`, `review.md`, `decisions.md`
  - 検証: `migration-progress.py --check --previous`, `env -u DISPLAY -u WAYLAND_DISPLAY ./scripts/aidev smoke`, 独立最終レビュー `FINDINGS: 0`, `./scripts/aidev verify --strict`
  - コミット・push・`main` マージ・push
