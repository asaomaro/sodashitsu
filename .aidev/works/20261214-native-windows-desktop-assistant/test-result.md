# 検証結果: Windows でネイティブ表示と関連操作を使う（T10.01.windows）

## 1. フォーマット・単体テスト・ビルド（T1）
- **HEAD**: `51644e51`
- **フォーマット**: `rustfmt --edition 2024 --check crates/desktop-assistant/src/{lib,windows_assistant,windows_assistant_main}.rs` → exit `0`
- **Linux 単体テスト＆リリースビルド**:
  - `CARGO_BUILD_JOBS=2 cargo test --release --locked -p sodashitsu-desktop-assistant --lib windows_assistant` → exit `0`（2 passed）
  - `CARGO_BUILD_JOBS=2 cargo test --release --locked -p sodashitsu-desktop-assistant --bin soda-desktop-assistant-win` → exit `0`（1 passed）
  - `CARGO_BUILD_JOBS=2 cargo build --release --locked -p sodashitsu-desktop-assistant --bin soda-desktop-assistant-win` → exit `0`
- **Windows MSVC 単体テスト＆リリースビルド** (`x86_64-pc-windows-msvc`, `--target-dir %TEMP%\soda-win-target`):
  - `cargo.exe test --release --locked -p sodashitsu-desktop-assistant --lib windows_assistant` → exit `0`（2 passed）
  - `cargo.exe test --release --locked -p sodashitsu-desktop-assistant --bin soda-desktop-assistant-win` → exit `0`（1 passed）
  - `cargo.exe build --release --locked -p sodashitsu-desktop-assistant --bin soda-desktop-assistant-win` → exit `0`
  - 生成物: `%TEMP%\soda-win-target\release\soda-desktop-assistant-win.exe`（PE `MZ` 確認済み, SHA-256 `c920ead84de295c2520d412e16e5a4fbef55c9e1ee2ed828266df0a62b36ea70`）

## 2. Windows 11 実機 4 種 Win32 窓＋設定 fail-closed＋認証境界スモーク（T2）
- **HEAD**: `d18e9aa5`
- **コマンド**: `python3 -m py_compile scripts/smoke_windows_desktop_assistant.py && timeout -k 5 120 python3 scripts/smoke_windows_desktop_assistant.py`
- **結果**: exit `0`
- **検証内容**:
  - 境界: `--help` exit `0`、不正引数・非ループバック・未設定 `SODA_SESSION` exit `2`、無効 43 文字 `SODA_SESSION` での `notices`/`conversation` exit `3`
  - 設定: `settings --save` で schema 1 JSON（`dark` / `always_on_top` / `tray_enabled: true`）永続化＆再読込、`schema: 2` 破損ファイルは exit `1` で拒否・元 SHA-256 不変
  - 実 Win32 トップレベル窓 4 種（`操舵室の立ち絵` / `操舵室の待機通知` / `操舵室の会話` / `操舵室の設定`）を `FindWindowW` + `IsWindowVisible` で可視観測し、`WM_CLOSE` で全 4 窓とも exit `0` 終了
  - サーバー PTY 継続: `run_id_preserved = "9334b905-7cc2-4036-a758-73558d84584b"`

## 3. 進捗台帳・標準スモーク（T3）
- `python3 scripts/migration-progress.py --check --previous <9607a92e>`: exit `0`（`受入重み 61.24/67 (91.4%)`、完全受入 `47/67 (70.1%)`、受入済み `186/225`、`T10.01.windows` のみ増分）
- `env -u DISPLAY -u WAYLAND_DISPLAY ./scripts/aidev smoke`: exit `0`（17/17 PASS, 4m38s）
