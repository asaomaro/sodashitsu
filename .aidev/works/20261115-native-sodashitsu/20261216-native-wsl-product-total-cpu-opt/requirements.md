# Requirements: 20261216-native-wsl-product-total-cpu-opt

## Goal
`20261216-native-wsl-product-total-perf` の正式測定で判明した WSL2 `product-total` の 2 つの CPU 超過原因（実製品バグおよび WebGL 再描画欠陥）を修正し、`T11.02.wsl-full` の AC2（idle 1/9/32 panes）および AC3（load 1/9/32 panes）を再測定して全受入基準（PSS ≤ 1.05×, CPU ≤ 1.05× または idle 絶対値 ≤ 2.0%）を満たしたうえで `T11.02.wsl-full` を `accepted` に進める。

## Root Causes Verified Before Design
1. **9/32 ペインアイドル CPU 超過（31.45% / 55.81% vs Node 3.85% / 6.50%）**:
   - `crates/protocol/src/agent_display.rs` は `Watch` の `panes` を最大 `MAX_PANES = 64` まで許容するが、`crates/server/src/runtime/ws.rs` の受信サイズ上限 `match request.method` に `Method::AgentDisplayWatch` が登録されておらず、デフォルト `1024` バイトにフォールバックしていた。
   - 7 ペイン以上（`RawPane` は `workspace_id`/`pane_id`/`run_id` の 3 UUID で 1 ペイン約 153B）では `agent_display_watch` の JSON が 1024B を超え（9 ペイン約 1.5 KiB、32 ペイン約 5.0 KiB、64 ペイン約 9.9 KiB）、`incoming_bytes > 1024` でサーバーが `code = 1008`（Policy Violation）強制切断 → ブラウザ自動再接続 → 全ペイン再購読・WebGL 再描画 → 再び `agent_display_watch` で強制切断という約 3.5 秒周期の無限ループが発生していた。
2. **1/32 ペイン負荷 CPU 超過（1p: 512.7% vs 434.0%, 32p: 453.1% vs 419.3%）**:
   - Role 別プロファイルにより、Rust 1p load の `soda serve` は 6.19%・`soda tui` は 4.04% に過ぎず、全体の 90% 超（408.07%）が `chrome --type=gpu-process`（SwiftShader WebGL）であることを確認した。
   - `web/src/terminal.ts` の `NativeDisplay.paint()` が毎フレーム無条件に `this.term.options.theme = theme(snapshot, this.term.options.theme)`（毎回新オブジェクト生成）および `cursorStyle` / `cursorBlink` を代入しており、xterm.js `@xterm/addon-webgl` のテクスチャアトラスを毎フレーム破棄・再構築させていた。
   - なお `added > 0`（スクロール時）の可視行再塗装は本ワークでは原則対象外とし、T2 の `--quick` 測定で load CPU が依然として予算超過する場合のみ追加検討する。

## Acceptance Criteria
- **AC1 (`AgentDisplayWatch` WS 受信上限修正 & 回帰テスト)**:
  - `crates/protocol/src/agent_display.rs` に `WATCH_REQUEST_BYTES`（`MAX_PANES = 64` に対応した有界値 `16 * 1024`）を定義し、`crates/server/src/runtime/ws.rs` で `Method::AgentDisplayWatch` に適用する。
  - 9 ペインおよび 64 ペインの `agent_display_watch` が 1008 切断されず受理され、`WATCH_REQUEST_BYTES` を超える入力は引き続き 1008 で拒否されることをサーバーテスト（修正前負対照あり）で検証する。
- **AC2 (`NativeDisplay.paint` 不要な theme/cursor 代入抑止 & テスト)**:
  - `web/src/terminal.ts` で `theme`（`foreground`/`background`/`cursor`）・`cursorStyle`・`cursorBlink` は `this.term.options` の現在値と異なる場合のみ代入し、外部からの `term.options.theme` 上書き（`TerminalRegistry.setTheme()`）とも整合させつつ WebGL テクスチャアトラス破棄を防ぐ。
  - `web/tests/terminal.test.ts` で、同一テーマ連続 `apply` では `term.options.theme` セッターが 1 回のみ呼ばれ、テーマ変更時および外部からの `term.options.theme` 上書き後は確実に再代入されることを検証する（修正前負対照あり）。`web/candidate/native-theme.test.ts` も通過することを確認する。
  - `web/dist/` を再ビルドし、`target/release/soda` を更新する（`soda-desktop-assistant` / `soda-desktop-webview` は変更なし）。
- **AC3 (`T11.02.wsl-full` 正式再測定 & 全基準 PASS)**:
  - 更新済み `target/release/soda`（HEAD 固定・SHA-256 記録）と `/tmp/soda-node-reference-full`（`176b2025`）を用い、`tools/perf/linux_paired_product_total.py` で AC2（`idle`, 1/9/32 panes × 3 rounds = 18 trials）および AC3（`load`, 1/9/32 panes × 3 rounds = 18 trials）を正式測定する。
  - 全 36 trial で failure=0、全 12 マニフェストが `protocol.py validate` 通過、かつ idle/load の 1/9/32 panes すべてで PSS ≤ 1.05×・CPU ≤ 1.05×（または idle 絶対値 ≤ 2.0%）を満たす。
  - AC4（desktop-standby）および AC5（webview-close）は `soda-desktop-assistant`/`soda-desktop-webview` バイナリが不変更（SHA-256 一致確認）かつ `soda`/`web` の本修正が WebView 終了 teardown 経路に影響しないため、`20261216-native-wsl-product-total-perf` の正式証拠を継承する。
- **AC4 (台帳・文書同期 & 検証)**:
  - `docs/migration/performance.md`、`docs/migration/progress.json`（`T11.02.wsl-full` → `accepted`）、`docs/migration/progress.md`、親 `tasks.md` を更新し、`python3 scripts/migration-progress.py --check --previous ...`、`aidev smoke`、独立最終レビュー（`FINDINGS: 0`）、`aidev verify --strict` を通す。
