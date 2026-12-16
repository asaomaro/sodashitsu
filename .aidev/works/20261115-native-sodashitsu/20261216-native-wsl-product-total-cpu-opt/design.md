# Design: 20261216-native-wsl-product-total-cpu-opt

## 1. `AgentDisplayWatch` WS 受信バイト上限の整合
- `crates/protocol/src/agent_display.rs`:
  - `pub const WATCH_REQUEST_BYTES: usize = 16 * 1024;` を追加する。
  - 根拠: `Watch` は `crate::graph::MAX_PANES`（64）件の `{workspace_id, pane_id, run_id}`（各約 153B）を受け取るため、最大正規ペイロードは約 9.9 KiB。16 KiB は 64 ペインの正規 JSON（空白込み含む）を確実に通しつつ、`ORDINARY_INPUT_BYTES`（16 KiB）以下かつ `client_message_bytes`（256 KiB+）より十分小さい有界値である。
- `crates/server/src/runtime/ws.rs`:
  - `let maximum = match request.method { ... }` に以下を追加する:
    ```rust
    #[cfg(target_os = "linux")]
    Method::AgentDisplayWatch => sodashitsu_protocol::agent_display::WATCH_REQUEST_BYTES,
    ```
  - 他の `Watch` / 複数ペイン系メソッド（`DisplaySubscribe`: 8192 等）は既存の明示上限を維持する。
- テスト (`crates/server/src/runtime/panes/tests/agent_display_ws.rs`):
  - 修正前負対照: 9 ペインの `agent_display_watch`（> 1024 バイト）を送ると修正前は 1008 切断されることを確認する。
  - 修正後: 9 ペインおよび 64 ペイン（`MAX_PANES`）が正常応答し、`WATCH_REQUEST_BYTES` 超過の不正大型フレームは 1008 で拒否されることを確認する。

- `crates/server/src/runtime/ws/agent_display.rs`:
  - `Scope` に `last_rows: Vec<Value>` を保持し、`AgentDisplayWatch` 初回応答時に `scope.last_rows = rows.clone()` を記録する。
  - `Screen::deliver()` で算出した `rows` が `scope.last_rows` と完全一致する場合（例: 全ペインが `Absent` のままプローブの `captured_at` だけ更新された場合）は `agent_display_changed` の送信をスキップする。`Observed`（`observed_at_ms`/`expires_at_ms`/`state`/`name` 等が変化）や `Absent`↔`Unknown`/`Observed` の状態遷移は `rows != scope.last_rows` となるため確実に配信される。
  - これにより 32 ペイン定常アイドル時に毎秒約 8 回発生していた空振り `agent_display_changed` 送信と 32 ペイン Vue リアクティブ再計算を抑止する。
- `crates/server/src/runtime/panes/hub.rs`:
  - `display_sample()` は `candidates.len() > 16` のとき `display_due` を `135ms`（≤ `STARTS_PER_SECOND` = 8/s の範囲内で、32 ペイン 1 周 ≈ 4.32s < `FRESH_MS` = 5.0s）に調整し、20 ペイン以上のアイドル時に全ペインが `"absent"` ↔ `"unknown"` 間で期限切れフリップし続ける現象を防ぐ。

## 2. `NativeDisplay.paint()` の不要な xterm オプション再代入抑止
- `web/src/terminal.ts`:
  - プライベートキャッシュは持たず、`paint()` 内で `this.term.options` の現在値と直接比較する（`TerminalRegistry.setTheme()` 等による外部からの `term.options.theme` 上書きと常に整合させるため）。
  - `nextTheme = theme(snapshot, this.term.options.theme)` と現在の `cur = this.term.options.theme` を比較し、`!cur || cur.foreground !== nextTheme.foreground || cur.background !== nextTheme.background || cur.cursor !== nextTheme.cursor` のときのみ `this.term.options.theme = nextTheme` を代入する。
  - `cursorStyle` / `cursorBlink` も `this.term.options.cursorStyle !== nextCursorStyle` / `this.term.options.cursorBlink !== h.cursor.blinking` のときのみ代入する。
  - `added > 0` 時の可視行再塗装は本設計では変更しない（T2 `--quick` で load CPU が予算超過する場合のみ追加検討する）。
- これにより、通常の連続 PTY 出力（`load` シナリオ）で毎フレーム発生していた `@xterm/addon-webgl` のテクスチャアトラス破棄・再構築がゼロになり、採用済み Vue の外観・機能・パレット切替には一切影響しない。
- `web/tests/terminal.test.ts` に同一テーマ連続 `apply`・テーマ変更・外部 `term.options.theme` 上書き後の再適用を検証する単体テストを追加し（修正前負対照あり）、`web/candidate/native-theme.test.ts` も実行する。その後 `pnpm --dir web build` で `web/dist/` を更新し、`CARGO_BUILD_JOBS=2 cargo build --release --locked -p sodashitsu-cli --bin soda` で埋め込み Web 資産を含む `target/release/soda` を再ビルドする。

## 3. 正式再測定・台帳更新計画
- `target/release/soda-desktop-assistant` と `target/release/soda-desktop-webview` は変更しないため、SHA-256 が `20261216-native-wsl-product-total-perf` 記録値と一致することを確認し、AC4（desktop-standby）および本修正が WebView 終了 teardown に影響しない AC5（webview-close）の正式結果を継承する。
- 新規 `target/release/soda` で `tools/perf/linux_paired_product_total.py` を以下の通り実行する:
  - `--scenario idle --panes 1,9,32` → `evidence/formal-product-idle.json.gz`（18 trials）
  - `--scenario load --panes 1,9,32` → `evidence/formal-product-load.json.gz`（18 trials）
  - 事前に `timeout -k 3 10 cmd.exe /c "powercfg /getactivescheme" </dev/null` で Balanced 電源プランを確認する。
- 全比較が PASS したら `docs/migration/progress.json` の `T11.02.wsl-full` を `accepted` に更新し、`python3 scripts/migration-progress.py --write`・`--check --previous` を実行、`docs/migration/performance.md` と親 `tasks.md` を同期する。
