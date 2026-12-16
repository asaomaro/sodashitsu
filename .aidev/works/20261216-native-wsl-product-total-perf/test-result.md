# 検証記録: WSL2で製品全体とデスクトップ待機をNode版と正式比較する（T11.02.wsl-full）

- **判定**: **受入見送り（未受入維持）** — PSS（全条件）・デスクトップ待機（PSS/CPU）・WebView 閉鎖（30/30）・コア短時間退行確認はすべて予算内だが、製品全体アイドル CPU（9・32 ペイン）および製品全体負荷 CPU（1・32 ペイン）が 1.05× 予算を超過したため、AC8.1 に従い `T11.02.wsl-full` は `remaining` のままとし、全実測データと原因調査対象を記録する。
- **対象 HEAD**: `5e02fb2d`（製品バイナリは `686ee0a472e07df46ba9cb02cbe721fb023bf24f` と同一）
- **電源プラン**: 前後とも Windows Balanced（`381b4222-f694-41f0-9685-ff5bb260df2e`）を `cmd.exe /c powercfg /getactivescheme` で照合
- **表示環境**: WSLg XWayland `DISPLAY=:0`, `GDK_BACKEND=x11`（`Xvfb` 未導入）

## 1. 固定成果物の識別（AC6.1 / AC7.1）
- **Rust（`rustc 1.100.0 (0ef1bc386 2026-11-09)`、`686ee0a472e07df46ba9cb02cbe721fb023bf24f`）**:
  - `target/release/soda`: SHA-256 `93f99eb3da678c60d0b35d9f46124075be9d6f978dd2a7ac31256e78f69a40a3`
  - `target/release/soda-desktop-assistant`: SHA-256 `42907aaa873c2451efd7469f64dab12153f2e7b78c1478e70912c26913cf368b`
  - `target/release/soda-desktop-webview`: SHA-256 `f03ce1e35d7830279417d4cff0452405d425e6bce965bd723280bdbefb5286a8`
- **固定 Node 基準版（`176b20258b2082fa92b70abebc07e08e3023caef`、`/tmp/soda-node-reference-full`）**:
  - `reference-source.tar`: SHA-256 `87fadbcdcc21c5bf8b673ce17373f2557a1a27d8af8e4ba3c18567e5fbe53644`
  - `pnpm-lock.yaml`: SHA-256 `3dcd2b45470dcad0320f2cca9abd47d9bd86ac430a0b3843a33816b714ec6965`
  - `node v26.13.1` (ABI 147): SHA-256 `d931c649850ffa7155b8ceffb400dc916ef325866e509cc52ae36e33e8fbb9a9`
  - `node-pty 1.2.0-beta.15` (`pty.node`): SHA-256 `123792d8f22f36d519b21dfb6f4b716f9b18b9e579085ea2840d0773d88d35fd`
  - `electron 45.1.0`: SHA-256 `e8163fea6fc43e35fd1c36d330a7f11ec4cf25ca7eb70aa66579af14b2c854da`（ユーザー承認のうえ `electron/install.js` で取得）
- **共通補助成果物**:
  - Playwright headless Chromium `153.0.8010.12` (`/home/asaomaro/.cache/ms-playwright/chromium-1243/chrome-linux64/chrome`): SHA-256 `8c599d43aec53f2460a31ae2f4af6bd863f8258b34ff519564bc5d4726bfaa1e`
  - VOICEVOX CORE `0.17.1`（`$HOME/.local/share/sodashitsu/voice-core/{python,runtime}`、`/usr/bin/python3`）

## 2. 単体試験（T2）
- `python3 tools/perf/test_linux_paired_product_total.py` → exit 0（3 passed、フル長合成マニフェスト 4 種すべて `protocol.py validate` 通過）
- `python3 tools/perf/test_protocol.py` → exit 0（18 passed）

## 3. AC6 コア短時間退行確認（`linux_tab_idle.py` 既定 5s/20 点 × 3）
- 生データ: `evidence/core-idle-sanity.json.gz`（展開後 SHA-256: `40b3ed1d0ba9be956f0f8d252b75e4c039dd3182edca74d937cae4b2f2693221`）
- 結果（すべて ≤0.70× 受入時 Node・CPU ≤0.50% を満たす）:
  - 1 ペイン: Rust PSS **40.59 MiB**（受入時 Node 166.66 MiB 比 **0.244×**、受入時 Rust 26.12 MiB 比 +14.47 MiB）、CPU **0.033%**
  - 9 ペイン: Rust PSS **60.94 MiB**（受入時 Node 149.46 MiB 比 **0.408×**、受入時 Rust 46.42 MiB 比 +14.52 MiB）、CPU **0.033%**
  - 32 ペイン: Rust PSS **118.44 MiB**（受入時 Node 171.88 MiB 比 **0.689×**、受入時 Rust 102.53 MiB 比 +15.91 MiB）、CPU **0.017%**
- 注記（AC6.4）: 受入時 Rust（`eed0a514`）からペイン数に依存しない一定 +14.5〜15.9 MiB 増（10% 超）。バイナリ常駐部増大（採用版 Vue 埋め込み等）に起因する定数増分として後続調査対象に記録。

## 4. AC5 WebView 閉鎖終了時間（30 回、予算 ≤5.0 秒）— **全通過**
- 生データ: `evidence/formal-webview-close.json.gz`（展開後 SHA-256: `f2af0250b0952b96d2d1a8ff9e536aeabc125f4d4b0bc3156b4b04da53a06cc1`）
- `protocol.py validate`: `eligibleRecord: true`（30/30 成功、失敗 0）
- 結果: 最大 **537.603 ms**、p95 **402.025 ms**（予算 5000.0 ms に対し約 1/10）。全 30 回で `WM_DELETE_WINDOW` による実閉鎖・WebKit 全子プロセス回収・同一 `run_id` の PTY 継続・再接続マーカー確認が成立。

## 5. AC4 ネイティブデスクトップ待機（ペイン 0・WebView 閉、6 試行）— **全通過**
- 生データ: `evidence/formal-desktop-standby.json.gz`（展開後 SHA-256: `1bd02996fd0080dde0286df720ec39d49d2366e506c4ab209676cacc5c968c7b`）
- `protocol.py validate`: 両版とも `eligibleRecord: true`（6/6 成功、各 540 点）
- 結果:
  - Node Electron 45: PSS 中央値 **353.13 MiB** / CPU **0.043%**
  - Rust GTK (`soda-desktop-assistant portrait`): PSS 中央値 **24.38 MiB**（**0.069×** = **93.1% 削減** ≪ 予算 0.60×）/ CPU **0.000%**（≪ 予算 0.500%）

## 6. AC2 製品全体アイドル（1・9・32 ペイン × 3 回 × 両版 ＝ 18 試行）— **PSS 全通過 / 9・32 ペイン CPU 超過**
- 生データ: `evidence/formal-product-idle.json.gz`（展開後 SHA-256: `9524b53ea0e5031731625b48ea437eb63e172c716897cadd61ec510866fbf949`）
- `protocol.py validate`: 全 6 マニフェスト `eligibleRecord: true`（18/18 成功、各 540 点）
- 結果:

| ペイン | Node PSS (MiB) | Rust PSS (MiB) | PSS 比 (≤1.05) | Node CPU | Rust CPU | CPU 予算 (≤1.05B) | 判定 |
|---:|---:|---:|---:|---:|---:|---:|---|
| 1 | 996.35 | 578.91 | 0.581× (PASS) | 2.577% | 1.933% | ≤2.706% | **PASS** |
| 9 | 1245.89 | 820.27 | 0.658× (PASS) | 3.851% | 31.453% | ≤4.044% | **CPU 超過 (8.17×)** |
| 32 | 1384.99 | 1032.81 | 0.746× (PASS) | 6.499% | 55.810% | ≤6.824% | **CPU 超過 (8.59×)** |

## 7. AC3 製品全体負荷（1・9・32 ペイン × 3 回 × 両版 ＝ 18 試行）— **PSS 全通過 / 1・32 ペイン CPU 超過**
- 生データ: `evidence/formal-product-load.json.gz`（展開後 SHA-256: `a439b01d745ba6ff335584e30d788eaf7ff631d9347f598e6137257075c839af`）
- `protocol.py validate`: 全 6 マニフェスト `eligibleRecord: true`（18/18 成功、全回 TUI＋ブラウザー drain 確認）
- 結果:

| ペイン | Node PSS (MiB) | Rust PSS (MiB) | PSS 比 (≤1.05) | Node CPU | Rust CPU | CPU 予算 (≤1.05B) | 判定 |
|---:|---:|---:|---:|---:|---:|---:|---|
| 1 | 1201.71 | 807.41 | 0.672× (PASS) | 434.017% | 512.731% | ≤455.718% | **CPU 超過 (1.181×)** |
| 9 | 1459.75 | 1011.34 | 0.693× (PASS) | 406.805% | 341.691% | ≤427.145% | **PASS** |
| 32 | 1616.97 | 1135.86 | 0.702× (PASS) | 419.286% | 453.083% | ≤440.250% | **CPU 超過 (1.081×)** |

## 8. 原因所見（後続最適化 work 向け）
- コア（`server`＋`tui`）単体の 9・32 ペイン待機 CPU は **0.033% / 0.017%**（AC6）であり、製品全体アイドル時の 9 ペイン **31.5%**・32 ペイン **55.8%** の CPU 消費は `web-browser`（採用版 Vue のマルチペイン描画・リサイズ監視・タイマー等）またはサーバーのブラウザ向け WS 配信経路に集中している。
- 負荷時の 1 ペイン CPU 差（Node 434% vs Rust 513%）も、Node 側がバイナリ生 PTY バイト列をブラウザ xterm.js へ転送するのに対し、Rust 側は `terminal_rows` JSON 変換＋フロント側再描画を行っている点が主因と見られる。後続の専用最適化 work でプロファイル採取→改善→再測定を行う。
