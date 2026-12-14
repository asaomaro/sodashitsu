# 検証結果: OS の音声で読み上げて停止する（T10.03.os-speech）

## 1. フォーマット・単体テスト・ビルド（T1）
- **HEAD**: `8f450ad0`
- **フォーマット**: `rustfmt --edition 2024 --check crates/desktop-assistant/src/{lib,os_speech,speech_main,main}.rs` → exit `0`
- **Linux 単体テスト＆リリースビルド**:
  - `CARGO_BUILD_JOBS=2 cargo test --release --locked -p sodashitsu-desktop-assistant --features native-ui --lib os_speech` → exit `0`（4 passed）
  - `CARGO_BUILD_JOBS=2 cargo test --release --locked -p sodashitsu-desktop-assistant --bin soda-desktop-speech` → exit `0`（1 passed）
  - `CARGO_BUILD_JOBS=2 cargo test --release --locked -p sodashitsu-desktop-assistant --features native-ui --bin soda-desktop-assistant` → exit `0`（14 passed）
  - `CARGO_BUILD_JOBS=2 cargo build --release --locked -p sodashitsu-desktop-assistant --features native-ui --bin soda-desktop-assistant --bin soda-desktop-speech` → exit `0`
- **Windows MSVC 単体テスト＆リリースビルド** (`x86_64-pc-windows-msvc`, `--target-dir %TEMP%\soda-win-target`):
  - `cargo.exe test --release --locked -p sodashitsu-desktop-assistant --lib os_speech` → exit `0`（4 passed）
  - `cargo.exe test --release --locked -p sodashitsu-desktop-assistant --bin soda-desktop-speech` → exit `0`（1 passed）
  - `cargo.exe build --release --locked -p sodashitsu-desktop-assistant --bin soda-desktop-speech` → exit `0`
  - 生成物: `%TEMP%\soda-win-target\release\soda-desktop-speech.exe`（PE `MZ` 確認済み, SHA-256 `3b3c6c2bb771a75a4815e43c2f22734e97243b0e1b7c932e286eaef18916ce13`）

## 2. Windows 11 実機 SAPI & Linux 境界スモーク（T2）
- **HEAD**: `47142c82`
- **コマンド**: `python3 -m py_compile scripts/smoke_os_speech.py && timeout -k 5 120 python3 scripts/smoke_os_speech.py`
- **結果**: exit `0`
- **検証内容**:
  - `win_voices`: `["Microsoft Haruka Desktop", "Microsoft Zira Desktop"]`（実 Windows 11 SAPI）
  - 終了コード境界: `--help` exit `0`、不正引数・空文字・範囲外 `--rate`/`--volume`/`--timeout-ms` exit `2`、存在しない音声名 exit `1`
  - 実デバイス読み上げ: `selected_voice = "Microsoft Haruka Desktop"`, `device_speak_elapsed_ms = 1813`, `status = "completed"`
  - 途中停止: 長文読み上げ中に stdin `"stop\n"` 送信 → `stop_elapsed_s = 0.029`, `status = "stopped"`, `residual_powershell_count = 0`（`Win32_Process` 実検査）
  - WAV 合成＆非上書き保護: `125,004` bytes（`data_bytes = 124,958`, `non_zero_bytes = 83,493` 非無音 PCM）、同一パス再実行は exit `1` で拒否され元ファイル SHA-256 不変
  - Linux 境界: `target/release/soda-desktop-speech` および `target/release/soda-desktop-assistant os-speech` 双方で `--help` exit `0`、不正 `--rate 99` exit `2`、`voices` 未導入時 `backend_unavailable`（exit `1`・構造化 JSON）を確認

## 3. 進捗台帳・標準スモーク（T3）
- `python3 scripts/migration-progress.py --check --previous <ba0d1675>`: exit `0`（`受入重み 60.84/67 (90.8%)`、完全受入 `47/67 (70.1%)`、受入済み `183/225`、`T10.03.os-speech` のみ増分）
- `env -u DISPLAY -u WAYLAND_DISPLAY ./scripts/aidev smoke`: exit `0`（17/17 PASS, 5m01s）
