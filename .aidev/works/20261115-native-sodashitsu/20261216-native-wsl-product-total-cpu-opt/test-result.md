# Test Result: 20261216-native-wsl-product-total-cpu-opt

## 固定成果物と環境
- **Pinned HEAD**: `25075a93ad7217ad0b95c7379ab5f7bbd2199108` (`rustc 1.100.0 (0ef1bc386 2026-11-09)`)
- **Rust バイナリ SHA-256**:
  - `target/release/soda`: `0bbef2ffc27a4ab32ff213c72eec7b7d05df0b3a35c530c7379a5cdc4d01fa21`
  - `target/release/soda-desktop-assistant`: `42907aaa873c2451efd7469f64dab12153f2e7b78c1478e70912c26913cf368b`（`20261216-native-wsl-product-total-perf` と同一・不変更）
  - `target/release/soda-desktop-webview`: `f03ce1e35d7830279417d4cff0452405d425e6bce965bd723280bdbefb5286a8`（同上・不変更）
- **Node 比較対象**: `176b2025`（`/tmp/soda-node-reference-full`, Node `v26.13.1`, Electron `45.1.0`, Chromium `153.0.8010.12`）
- **電源プラン**: 測定前後とも Windows Balanced (`381b4222-f694-41f0-9685-ff5bb260df2e`) を `timeout -k 3 10 cmd.exe /c "powercfg /getactivescheme" </dev/null` で確認。

## 回帰テスト・負対照結果
1. **T1 (`AgentDisplayWatch` WS 受信上限 16 KiB)**:
   - 負対照（修正前）: `CARGO_BUILD_JOBS=2 cargo test --release --locked -p sodashitsu-server --lib display_watch_accepts_multi_pane_scope` → exit 101（9 ペイン `agent_display_watch` が 1024B 上限で 1008 切断され失敗）。
   - 修正後: `rustfmt --edition 2024 --check` OK、`cargo test --release --locked -p sodashitsu-server --lib agent_display_ws` → **3/3 PASS**（9 ペイン・64 ペイン受理、16 KiB 超は 1008 拒否）。
2. **T2 (`NativeDisplay.paint` 不要な `term.options.theme`/`cursor` 再代入抑止)**:
   - 負対照（修正前）: `npx vitest run tests/terminal.test.ts` → exit 1（`expected 2 to be 1`、同一テーマ 2 フレーム目で余計に `term.options.theme` 代入）。
   - 修正後: `npx vitest run tests/terminal.test.ts candidate/native-theme.test.ts` → **19/19 PASS**（`terminal.test.ts` 15/15 + `native-theme.test.ts` 4/4、外部 `term.options.theme` 上書き後の再同期も検証）、`npm run build` OK。
3. **T2b (`agent_display_changed` 同一 `rows` 重複抑止 + `>16` ペイン 135ms 観測周期整合)**:
   - `rustfmt --edition 2024 --check` OK、`cargo test --release --locked -p sodashitsu-server --lib agent_display_ws` **3/3 PASS**。
   - 定常 32p idle 確認: `agent_display_changed` 送信回数 **64 回/8s → 0 回/8s**、30s ウォームアップ後 CPU **55.81% → 5.20%**。

## T3: 正式再測定結果（全 36/36 試行有効・failure=0・全 12 マニフェスト `validRecord=True, eligibleRecord=True`）

### Product-Total Idle（1・9・32 ペイン × 3 ラウンド = 18 試行）
- 生データ: [`evidence/formal-product-idle.json.gz`](evidence/formal-product-idle.json.gz)
- SHA-256: `4d0d782194137d4ccb775edf3964b37b297b4ed793aeb0a9b6160c774b98c279`

| ペイン | Node PSS (MiB) | Rust PSS (MiB) | PSS 比 (予算 ≤1.05×) | Node CPU | Rust CPU | CPU 比 (上限 1.05×) | 判定 |
|---:|---:|---:|---:|---:|---:|---:|:---:|
| 1 | 1000.99 | 572.06 | 0.571× | 3.101% | 2.140% | 0.690× (≤3.256%) | PASS |
| 9 | 1232.57 | 701.60 | 0.569× | 3.901% | 2.376% | 0.609× (≤4.096%) | PASS |
| 32 | 1374.26 | 780.77 | 0.568× | 6.656% | 3.283% | 0.493× (≤6.989%) | PASS |

### Product-Total Load（1・9・32 ペイン × 3 ラウンド = 18 試行）
- 生データ: [`evidence/formal-product-load.json.gz`](evidence/formal-product-load.json.gz)
- SHA-256: `50e4480813b8c637f11a51727cfb0b74e58bb4f8d5c3ad368c38bc2ec17b7a1d`

| ペイン | Node PSS (MiB) | Rust PSS (MiB) | PSS 比 (予算 ≤1.05×) | Node CPU | Rust CPU | CPU 比 (上限 1.05×) | 判定 |
|---:|---:|---:|---:|---:|---:|---:|:---:|
| 1 | 1198.89 | 836.96 | 0.698× | 542.040% | 469.054% | 0.865× (≤569.142%) | PASS |
| 9 | 1444.62 | 1021.74 | 0.707× | 521.649% | 415.158% | 0.796× (≤547.731%) | PASS |
| 32 | 1597.58 | 1107.63 | 0.693× | 509.816% | 374.998% | 0.736× (≤535.306%) | PASS |

### Desktop Standby（AC4）・WebView Close（AC5）継承
- `soda-desktop-assistant`（`42907aaa...`）および `soda-desktop-webview`（`f03ce1e3...`）のバイナリは不変更であり、本修正は WebView 終了 teardown 経路に影響しないため、`20261216-native-wsl-product-total-perf` の正式結果（Desktop Standby: 24.38 vs 353.13 MiB = **0.069×**, CPU **0.000%** PASS、WebView Close: **30/30 PASS**, max **537.6 ms** ≤ 5000 ms）を継承する。

## 受入判定
全 6 比較（idle 1/9/32p, load 1/9/32p）および継承 AC4/AC5 がすべて基準を満たしたため、`T11.02.wsl-full` を `accepted` へ更新する。
