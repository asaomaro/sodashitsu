# 検証結果: 20261212-native-wsl-full-release（T11.01.wsl-full / T11.03.wsl-full）

## 対象・固定バイナリー
- 対象 HEAD（作業開始ベース）: `fc9a78fb`（`main`、製品 Rust コード変更なし）
- 実行環境: 実機 WSL2（`WSL_INTEROP`/`WSL_DISTRO_NAME`）+ WSLg（`DISPLAY=:0`, `GDK_BACKEND=x11`, `NO_AT_BRIDGE=0`, `PULSE_SERVER=unix:/mnt/wslg/PulseServer`, GTK 3.24.41 / WebKitGTK 2.52.6 / AT-SPI / PipeWire+ALSA `aplay` / VOICEVOX CORE 0.17.1）
- 固定 release バイナリー SHA-256:
  - `target/release/soda`: `7deb3f2a9a47cd154c588b35d998f15cfd5becfde0d80289247b9c1b3a2c9536`
  - `target/release/sodactl`: `26c8b12567d06b0700578feb0f4bc7231354ddb7878a60aab79283685b427d03`
  - `target/release/soda-desktop-assistant`: `f89b2dc67f33828adaa6250622e53c16c1f227d0b0f1a98838d67165b15a48a1`
  - `target/release/soda-desktop-webview`: `f03ce1e35d7830279417d4cff0452405d425e6bce965bd723280bdbefb5286a8`

## 実行記録

### 1. コア互換＋WSL2/WSLg 全配布アーカイブ新規導入・通常更新・障害復旧 E2E（AC1 / AC2 / AC4）
- コマンド: `GDK_BACKEND=x11 NO_AT_BRIDGE=0 dbus-run-session -- python3 scripts/smoke_wsl_full_release.py`
- 結果: **exit 0（56s）**
- 観測出力:
  - `ok core archive compatibility verified via smoke_linux_release.extract(): sodashitsu-linux-x86_64-fc9a78fbbee8.tar.gz`
  - `ok full archives verified (v1=sodashitsu-linux-x86_64-full-de7c966d8ad3.tar.gz, v2=sodashitsu-linux-x86_64-full-fc9a78fbbee8.tar.gz)`
  - `ok v1 fresh install (unauth=401, sodactl, PTY, Node ext approved, voice, WSLg GTK+WebView)`
  - `ok v1 SIGTERM clean stop & old PTY shell terminated (pid=3850461)`
  - `ok v1->v2 normal upgrade (session+workspace+approved ext+desktop.json preserved, v2 voice+WebView+PTY)`
  - `ok startup failure (state SHA-256 unchanged) & full recovery (workspace+ext+desktop.json+PTY)`
  - `PASS: WSL2 + WSLg full release install, upgrade, and recovery E2E`

### 2. ドキュメント・台帳・標準スモーク（AC3 / AC4 / AC5）
- `docs/linux-release.md`: `--full` / `--prebuilt-dir` アーカイブ構成、WSL2 + WSLg 機能別提供水準表（非対応境界含む）、全配布要素の通常更新・障害復旧手順を追記。
- `python3 scripts/migration-progress.py --check --previous /tmp/prev-progress-t1101-03-wsl.json`: **exit 0**（`OK: 受入重み 58.98/67 (88.0%）、完全受入 47/67 (70.1%)。行内訳: 完全 47、部分 19、未受入 1。段階: 受入済み 169/225 件`）。
- `./scripts/aidev smoke`: **exit 0（17/17 本 PASS）**。
- 独立 `cross` レビュー: Round 1 `FINDINGS: 1`（v1 `SIGTERM` 正常終了＆旧 PTY シェル終了確認の実装）→ 修正＆再実行後 Round 2 `FINDINGS: 0`。
