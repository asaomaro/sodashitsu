# 検証結果: 20261212-native-windows-cli（T9.01.windows）

## 対象・ビルド成果物
- 対象 HEAD（作業開始ベース）: `3a058241`（`main`）
- 製品変更: `crates/sodactl/Cargo.toml` 1 行のみ（`sodashitsu-extension-host = { workspace = true, features = ["registration"] }`、`Cargo.lock` 変更なし）
- 実行環境: 実機 Windows 11 ホスト（`rustc 1.100.0 (0ef1bc386 2026-11-09)` / `cargo 1.100.0`, `x86_64-pc-windows-msvc`, Visual Studio 2019 BuildTools）＋WSL2 隔離 `soda`
- バイナリー SHA-256:
  - Windows `sodactl.exe`（`x86_64-pc-windows-msvc`）: `c323a73eddb118f118ee625c07cf11e65df03ed3e558151c91e0ffef0d54db58`
  - Linux `target/release/soda`: `7deb3f2a9a47cd154c588b35d998f15cfd5becfde0d80289247b9c1b3a2c9536`

## 実行記録

### 1. 負対照→正例（Windows MSVC リリースビルド）および Linux `sodactl` 単体試験（AC1 / T1）
- **負対照（修正前 `3a058241`）**:
  - コマンド: Windows PowerShell `cargo build --release --locked --manifest-path "\\wsl.localhost\Ubuntu\workspaces\sodashitsu-rust\Cargo.toml" --target-dir "C:\Users\makku\AppData\Local\Temp\soda-win-target" -p sodactl --bin sodactl`
  - 結果: **exit 1**（`error[E0433]: cannot find 'registration' in 'sodashitsu_extension_host'` at `crates\sodactl\src\ext.rs:90:44`）
- **正例（`crates/sodactl/Cargo.toml` 修正後）**:
  - コマンド: 同上
  - 結果: **exit 0（1m 16s）**、`sodactl.exe` 生成確認（SHA-256: `c323a73eddb118f118ee625c07cf11e65df03ed3e558151c91e0ffef0d54db58`）
- **Linux `sodactl` 全単体・結合試験（実 UID 環境）**:
  - コマンド: `PATH="$HOME/.cargo/bin:$PATH" CARGO_BUILD_JOBS=2 cargo test --release --locked -p sodactl`
  - 結果: **exit 0（37s、全 21 スイート・209 passed・0 failed）**

### 2. Windows 11 実機配布 `.zip` 展開・`sodactl.exe` E2E（AC2 / T2）
- コマンド: `python3 scripts/smoke_windows_cli.py`
- 結果: **exit 0**
- 観測出力:
  - `ok Windows CLI zip verified (sodashitsu-windows-x86_64-cli-3a058241e153.zip, exe_sha256=c323a73eddb118f1...)`
  - `PASS: Windows 11 native sodactl.exe packaged launch, auth, state, and logout revocation E2E`
- 確認項目: `.zip` 生成・Windows `%TEMP%` 展開・`manifest.json` SHA-256/bytes・PE `MZ` 検証、および展開済み `sodactl.exe` の `--help`(0)・`SODA_SESSION` 未設定(2)・非ループバック HTTP URL(2)・不正 43 文字 `SODA_SESSION`(3)・`login`(0, 43 文字)・`session`(0, `{"authenticated":true}`)・`state`(0, 単一行 JSON `snapshot`)・`logout`(0, `{"authenticated":false}`)・ログアウト後 `session`(3 失効)。

### 3. ドキュメント・台帳・標準スモーク（AC3 / AC4 / AC5）
- `docs/sodactl.md`: Windows x86_64 MSVC 配布 `sodactl.exe` のアーカイブ構成・起動/認証/状態取得/終了・終了コード契約（0/2/3）および除外境界を追記。
- `python3 scripts/migration-progress.py --check --previous /tmp/prev-progress-t901-win.json`: **exit 0**（`OK: 受入重み 59.15/67 (88.3%）、完全受入 47/67 (70.1%)。行内訳: 完全 47、部分 19、未受入 1。段階: 受入済み 170/225 件`）。
- `./scripts/aidev smoke`: **exit 0（17/17 本 PASS）**。
- 独立 `cross` レビュー: **FINDINGS: 0**（製品修正・配布契約・文書・台帳すべて整合）。
