# Test Result: 20261216-20261217-native-windows-perf (`T11.02.windows`)

## 1. 測定環境・対象バイナリ・来歴

- **OS**: `Windows-11-10.0.26300-SP0`（サーバー側ホスト: WSL2 Ubuntu 24.04）
- **ハードウェア**: `AMD64 Family 26 Model 36 Stepping 0, AuthenticAMD (24 logical cores)`
- **電源プラン**: Windows `Balanced`（`GUID: 381b4222-f694-41f0-9685-ff5bb260df2e`）を両正式測定の前後で `timeout -k 3 10 cmd.exe /c "powercfg /getactivescheme"` により直接確認（注: ハーネス内 `win_power_mode()` は日本語 Windows の Shift-JIS 出力に対する UTF-8 デコード失敗で JSON 上 `"unknown"` にフォールバックしたが、測定前後の実測は `Balanced` で一致）
- **参照版（Node.js）**:
  - ソース: `176b20258b2082fa92b70abebc07e08e3023caef`（`/tmp/soda-node-reference-full/reference-source.tar` を Windows 側 `%TEMP%\soda-win-node-ref\source` へ隔離展開・ビルド）
  - Windows 隔離ランタイム: Node `v26.13.1` + `pnpm 10.34.10`（`%TEMP%\soda-win-node-26.13.1\node-v26.13.1-win-x64`、システム Node 不変更）
  - Electron 45 Windows バイナリ SHA-256: `c579acaab64b1c456bda1693cdf1a2ec7e4de7738b0e2d1b6349d60e8087143c`
- **候補版（Rust）**:
  - Windows Desktop (`soda-desktop-assistant-win.exe`, commit `7ddeeecab9f8964423d12f5c6ea93b86d47d152c`): SHA-256 `dce68e8d7d4b2765de37b33e8e2e809045c78f75d7203bd0ca97abf9e8b86426`
  - Windows TUI (`soda-tui.exe`, commit `d5df6856657b12d8cf7fe9c22dc8c4160144ad4c`): SHA-256 `b96c7a0c27eb4817fed7d6d6c5463553037a24eaa85e100147e9e07322bb0ca6`
  - WSL2 サーバー (`target/release/soda`): SHA-256 `0bbef2ffc27a4ab32ff213c72eec7b7d05df0b3a35c530c7379a5cdc4d01fa21`
- **コレクタ・単体試験**:
  - `python3 -m unittest tools/perf/test_windows_paired_perf.py tools/perf/test_protocol.py` → **21/21 PASS**（`test_windows_paired_perf.py` 3/3 + `test_protocol.py` 18/18）

## 2. Windows 11 正式測定結果（全 24 試行 failure=0, scheduleErrors=0）

### 2.1 Desktop Standby (`desktop-standby`: `native-desktop`, ペイン 0, WebView 閉, 60s warmup + 180s @ 1s × 3 往復 = 6 試行)

- **生データ**: `evidence/formal-windows-desktop-standby.json.gz`
  - SHA-256: `34699d2927c184f559ac7f895a1606e530c8f3db22ab2bce5c86f616c77c1f62`
- **`protocol.py validate` 検証結果（全 4 マニフェスト）**:
  - `reference-private-bytes`: `validRecord=True, eligibleRecord=True, failures=0`
  - `reference-working-set`: `validRecord=True, eligibleRecord=True, failures=0`
  - `candidate-private-bytes`: `validRecord=True, eligibleRecord=True, failures=0`
  - `candidate-working-set`: `validRecord=True, eligibleRecord=True, failures=0`

| 指標 | Node Electron 45 Windows（3 試行・540 標本） | Rust `soda-desktop-assistant-win.exe`（3 試行・540 標本） | Rust / Node 比 | 予算 | 判定 |
|---|---:|---:|---:|---|---|
| **Private Bytes 中央値** (min / max) | 144.75 MiB (143.82 / 146.91) | **1.40 MiB** (1.38 / 1.46) | **0.0097×** (-99.0%) | ≤ 0.50× | **PASS** |
| **Working Set 中央値** (min / max) | 380.10 MiB (374.11 / 380.78) | **9.92 MiB** (9.89 / 9.95) | **0.0261×** (-97.4%) | ≤ 0.60× | **PASS** |
| **平均 CPU%** (1 論理コア = 100%) | 0.107% | **0.000%** | — | ≤ 0.500% | **PASS** |

### 2.2 TUI Client (`tui-client`: 1 / 9 / 32 ペイン構成待機, 132×43, scrollback 5000, 60s warmup + 180s @ 1s × 3 往復 = 18 試行)

- **生データ**: `evidence/formal-windows-tui-client.json.gz`
  - SHA-256: `478c933096d34b5536b095cfc9b117d0013292d8f696c6b93371c6f3f5b29f4e`
- **試行健全性**: 18/18 試行 `failure=None`, `scheduleErrors=0`, PID + `CreationTime` 一致確認
- **同条件注記**:
  - **1 ペイン**: 両版とも単一ペイン描画の完全同条件。
  - **9・32 ペイン**: WSL2 側サーバーは両版とも同一 2 分木レイアウトの N ペインを保持するが、Rust `soda-tui.exe` は単一ペイン attach 仕様であるのに対し Node `@sodashitsu/tui` はタブ全体を描画する仕様差がある（JSON `equivalenceNote` に明記）。

| ペイン数 | 指標 | Node `@sodashitsu/tui` (Windows) | Rust `soda-tui.exe` (Windows) | Rust / Node 比 | 予算 | 判定 |
|---:|---|---:|---:|---:|---|---|
| **1p** | Private Bytes 中央値 (min / max) | 84.93 MiB (84.12 / 85.82) | **1.37 MiB** (1.34 / 1.48) | **0.0161×** (-98.4%) | ≤ 0.70× | **PASS** |
| **1p** | Working Set 中央値 (min / max) | 78.61 MiB (77.98 / 78.96) | **7.22 MiB** (7.20 / 7.31) | **0.0919×** (-90.8%) | 参考併記 | PASS |
| **1p** | 平均 CPU% | 0.017% | **0.000%** | — | ≤ 0.500% | **PASS** |
| **9p** | Private Bytes 中央値 (min / max) | 87.95 MiB (87.75 / 88.21) | **1.35 MiB** (1.35 / 1.38) | **0.0154×** (-98.5%) | ≤ 0.70× | **PASS** |
| **9p** | Working Set 中央値 (min / max) | 81.43 MiB (81.36 / 81.50) | **7.23 MiB** (7.23 / 7.25) | **0.0888×** (-91.1%) | 参考併記 | PASS |
| **9p** | 平均 CPU% | 0.020% | **0.003%** | — | ≤ 0.500% | **PASS** |
| **32p** | Private Bytes 中央値 (min / max) | 94.98 MiB (93.81 / 95.47) | **1.50 MiB** (1.35 / 1.50) | **0.0158×** (-98.4%) | ≤ 0.70× | **PASS** |
| **32p** | Working Set 中央値 (min / max) | 88.11 MiB (87.88 / 88.95) | **7.34 MiB** (7.23 / 7.34) | **0.0833×** (-91.7%) | 参考併記 | PASS |
| **32p** | 平均 CPU% | 0.014% | **0.006%** | — | ≤ 0.500% | **PASS** |

### 2.3 Windows `server-tui` 比較の扱い

- **判定**: **比較不成立**
- **理由**: Rust `soda serve` は Linux / WSL2 専用であり、Windows ネイティブサーバーが存在しないため、Windows 上の `server-tui` 同条件比較は成立しない（2026-12-16 利用者判断に基づき、Desktop アプリと TUI クライアントのみを正式比較対象とし、`server-tui` は比較不成立として記録）。

## 3. 受入判定と追加検証

- **全予算判定**: Desktop Standby（Private Bytes / Working Set / CPU）および TUI Client 1/9/32p（Private Bytes / CPU、Working Set 併記）のすべてが予算を通過したため、**`T11.02.windows` を `accepted` として受入**する。
- **`aidev smoke`**: `env -u DISPLAY -u WAYLAND_DISPLAY ./scripts/aidev smoke` → **PASS (`exit 0, 17 本`)**。
- **台帳整合**: `python3 scripts/migration-progress.py --check --previous /tmp/prev-progress-windows-perf.json` → **OK（受入重み 63.12/67 = 94.2%、完全受入 51/67 = 76.1%、受入段階 200/225 件）**。
