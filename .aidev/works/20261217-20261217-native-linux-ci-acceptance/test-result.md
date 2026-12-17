# Test Result: 20261217-20261217-native-linux-ci-acceptance (`T11.01.linux-core`, `T11.01.linux-full`, `T11.02.linux-native`, `T11.03.linux-native`)

## 1. 非 WSL ネイティブ Linux リリース・更新・復旧（GitHub Actions 実行 `50070502887`、`ubuntu-latest`）
- **結果**: `success`（14m28s、ジョブ ID `154364463294`）
- **配布バイナリ SHA-256（`ubuntu-latest` ビルド）**:
  - `target/release/soda`: `67807327d016455d3a7d6bbaca27f0517f960eb432a02dd4e7d172d0ebb4dec3`
  - `target/release/sodactl`: `3009ab0a0f098ff8d20f55d81150f9278d9c933d686589dd73e8db7402ff7724`
  - `target/release/soda-desktop-assistant`: `256e665cef70779ac5c13633ee359111f64335418af87530622cf747db872010`
  - `target/release/soda-desktop-webview`: `9e7c7041d7720fccb107dd120c517f0650c6cae168617af964c63da24d3c126a`
  - `target/release/soda-desktop-speech`: `13a80568cc2ac71b800838db61de01c825dda40ab7136e68e7151aa8b5a11618`
  - `target/release/soda-desktop-recorder`: `5ecf004354fce3158d9b72634d566d6173716b65cd4748e3e6b77eabc1625de1`
- **`T11.01.linux-core`（`scripts/smoke_linux_release.py`、v1 `c4a7598f` → v2 `8ace8e1d`）**: **8/8 PASS**
- **`T11.01.linux-full` & `T11.03.linux-native`（`scripts/smoke_linux_native_release.py`、`Xvfb` + `dbus-run-session` + AT-SPI）**: **全項目 PASS**（コア互換、全配布 v1/v2 `manifest.json`・権限・`voice-core` 資産照合、未認証 401、`sodactl`、実 PTY、Node.js JS 拡張承認＆稼働、GTK3 設定窓＆WebKitGTK WebView 起動/閉鎖/WebKit 回収、v1→v2 通常更新保全、ポート競合起動失敗時の全状態 SHA-256 不変＆復旧）

## 2. 非 WSL ネイティブ Linux 正式性能比較（`T11.02.linux-native`、GitHub Actions 実行 `50071629178` & `50060126030`）
- **条件**: 非 WSL Ubuntu 24.04 x86_64 GNU（`ubuntu-latest` VM）、Node 基準版 `asaomaro/sodashitsu-ts@adb7e3f5470ec0f88c6f45e4823666ac8002e34e`（`176b2025~1`）vs Rust 固定版 `soda`（SHA-256 `67807327...`）。`fixtures/perf/conditions.json` 準拠（1/9/32 ペイン・132×43・scrollback 5000）。全 5 シナリオ **30/30 マニフェストが `validRecord=True, eligibleRecord=True, failures=0`、`artifactError=None`**。
- **`idle`（18 試行、実行 `50060126030` アーティファクト `linux-native-perf-idle-results`）**:
  - 1p: PSS 比 `0.2873×`（PASS）, CPU `0.0259%` vs `0.5481%`（PASS）
  - 9p: PSS 比 `0.3988×`（PASS）, CPU `0.0278%` vs `1.2240%`（PASS）
  - 32p: PSS 比 `0.5939×`（PASS）, CPU `0.0315%` vs `6.5369%`（PASS、207× 低 CPU）
- **`load`（18 試行、実行 `50071629178` アーティファクト `linux-native-perf-fast-results`）**:
  - 1p: PSS 比 `0.2835×`（PASS）, CPU `4.20%` vs `7.06%`（PASS）
  - 9p: PSS 比 `0.3554×`（PASS）, CPU `4.78%` vs `9.66%`（PASS）
  - 32p: PSS 比 `0.5570×`（PASS）, CPU `5.14%` vs `16.30%`（PASS、3.17× 低 CPU）
- **`input-latency`（p95、実行 `50071629178`）**: 1p `0.829 vs 4.618 ms` / 9p `0.789 vs 4.937 ms` / 32p `0.826 vs 8.009 ms`（**全 PASS**）
- **`layout-rpc`（p95、実行 `50071629178`）**: 1p `0.243 vs 0.326 ms` / 9p `0.287 vs 0.309 ms` / 32p `0.191 vs 0.483 ms`（**全 PASS**）
- **`terminal-snapshot`（p95、実行 `50071629178`）**: 1p `0.965 vs 2.559 ms` / 9p `1.057 vs 1.825 ms` / 32p `1.111 vs 1.965 ms`（**全 PASS**）

## 3. 台帳同期・`verify --strict`
- `python3 scripts/migration-progress.py --check --previous /tmp/prev-progress-linux-native.json`: exit `0`（`65.29/67 (97.5%), 53/67 complete (79.1%), 211/225`）
- `./scripts/aidev verify --strict`: exit `0`（`OK`）
