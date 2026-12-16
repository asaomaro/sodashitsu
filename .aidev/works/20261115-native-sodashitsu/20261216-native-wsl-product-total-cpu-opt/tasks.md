# Tasks: 20261216-native-wsl-product-total-cpu-opt

- [x] **T1: `AgentDisplayWatch` WS 上限修正と負対照・回帰テスト**
  - 対象: `crates/protocol/src/agent_display.rs`, `crates/server/src/runtime/ws.rs`, `crates/server/src/runtime/panes/tests/agent_display_ws.rs`
  - 壊れ得る操作: 9〜64 ペイン表示時の `agent_display_watch` 購読、サイズ超過フレーム拒否（1008）
  - 検証: 修正前負対照テスト（9 ペインで 1008 失敗確認）→ 修正後 `cargo test --release --locked -p sodashitsu-protocol agent_display`・`cargo test --release --locked -p sodashitsu-server agent_display_ws` (3/3 PASS)
  - コミット & push

- [x] **T2: `NativeDisplay.paint` の不要な theme/cursor 代入抑止と `web/dist/`・`soda` 再ビルド**
  - 対象: `web/src/terminal.ts`, `web/tests/terminal.test.ts`, `web/dist/`
  - 壊れ得る操作: 端末描画、パレット・テーマ切替、外部 `TerminalRegistry.setTheme()` 上書き後の再適用、カーソル形状・点滅変更
  - 検証: 修正前負対照（`web/tests/terminal.test.ts` `expected 2 to be 1`）→ 修正後 `terminal.test.ts` (15/15) + `web/candidate/native-theme.test.ts` (4/4)、`npm run build`、`CARGO_BUILD_JOBS=2 cargo build --release --locked --bin soda`、`--quick` 確認（9p idle 31.45%→6.62% vs Node 6.14%、1p load 477.3% vs Node 596.8% [0.800x PASS]）
  - コミット & push

- [x] **T2b: `agent_display_changed` 同一 `rows` 重複配信抑止 + 32p 観測周期整合と `soda` 再ビルド**
  - 対象: `crates/server/src/runtime/ws/agent_display.rs`, `crates/server/src/runtime/panes/hub.rs`
  - 壊れ得る操作: `agent_display_watch` 初回応答および状態変化時の `agent_display_changed` 配信、32 ペイン時の観測鮮度維持
  - 検証: `rustfmt --edition 2024 --check`、`cargo test --release --locked -p sodashitsu-server --lib agent_display_ws` (3/3 PASS)、`cargo build --release --locked --bin soda` (SHA `0bbef2ff...`)、定常 32p idle 確認（`agent_display_changed` 64→0 回/8s、CPU 14.76%→5.20% vs Node 7.01%）
  - コミット & push

- [ ] **T3: WSL2 `product-total`（idle / load 1,9,32 panes）正式再測定**
  - 対象: `evidence/formal-product-idle.json.gz`, `evidence/formal-product-load.json.gz`
  - 検証: 電源プラン Balanced 確認、36/36 trials failure=0、全 12 manifest `protocol.py validate` PASS、全 1/9/32 panes で PSS/CPU 基準 PASS、`soda-desktop-assistant`/`soda-desktop-webview` SHA-256 不変更確認

- [ ] **T4: 記録・台帳同期・`aidev smoke`・独立最終レビュー・`main` マージ**
  - 対象: `docs/migration/performance.md`, `docs/migration/progress.json`, `docs/migration/progress.md`, 親 `tasks.md`, 本ワーク `test-result.md`, `review.md`
  - 検証: `python3 scripts/migration-progress.py --write` & `--check --previous`、`env -u DISPLAY -u WAYLAND_DISPLAY ./scripts/aidev smoke`、独立最終レビュー `FINDINGS: 0`、`./scripts/aidev verify --strict`
  - コミット・push・`main` マージ・push
