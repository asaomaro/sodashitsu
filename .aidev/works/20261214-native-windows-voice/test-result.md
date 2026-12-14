# 検証結果: Windows で Python 合成から再生・停止する（T10.04.windows）

## 1. フォーマット・単体テスト・ビルド（T1）
- **HEAD**: `c47c456c`
- **フォーマット**: `rustfmt --edition 2024 --check crates/desktop-assistant/src/{lib,windows_voice,voice_main}.rs` → exit `0`
- **Linux 単体テスト＆リリースビルド**:
  - `CARGO_BUILD_JOBS=2 cargo test --release --locked -p sodashitsu-desktop-assistant --lib windows_voice` → exit `0`（3 passed）
  - `CARGO_BUILD_JOBS=2 cargo test --release --locked -p sodashitsu-desktop-assistant --bin soda-desktop-voice` → exit `0`（1 passed）
  - `CARGO_BUILD_JOBS=2 cargo build --release --locked -p sodashitsu-desktop-assistant --bin soda-desktop-voice` → exit `0`
- **Windows MSVC 単体テスト＆リリースビルド** (`x86_64-pc-windows-msvc`, `--target-dir %TEMP%\soda-win-target`):
  - `cargo.exe test --release --locked -p sodashitsu-desktop-assistant --lib windows_voice` → exit `0`（3 passed）
  - `cargo.exe test --release --locked -p sodashitsu-desktop-assistant --bin soda-desktop-voice` → exit `0`（1 passed）
  - `cargo.exe build --release --locked -p sodashitsu-desktop-assistant --bin soda-desktop-voice` → exit `0`
  - 生成物: `%TEMP%\soda-win-target\release\soda-desktop-voice.exe`（PE `MZ` 確認済み, SHA-256 `0f5476e3a16376f6509e295d6f0cbf883ab517a1b3277800deb8e80056e1ba0c`）

## 2. Windows 11 実機 Python 合成＋`waveOut` 再生・停止・再再生スモーク（T2）
- **HEAD**: `db73cf6f`
- **コマンド**: `python3 -m py_compile scripts/smoke_windows_voice.py && timeout -k 5 120 python3 scripts/smoke_windows_voice.py`
- **結果**: exit `0`
- **検証内容**:
  - 実 Python: `C:\Python314\python.exe`＋`worker.py` 契約ワーカー
  - CLI 境界: `--help` exit `0`、不正引数・相対パス・空文字・非数値 `--device abc` exit `2`
  - 実 `waveOut` 出力デバイス 5 台検出（`スピーカー (Realtek(R) Audio)` 等）
  - `speakers`: ループバック HTTP 取得成功・残留 `python.exe` 0 件（`Win32_Process` 検査）
  - `synthesize --output`: 有効 WAV `9644` バイト保存、同一パス再実行は exit `1` 拒否・元 SHA-256 不変
  - `speak --device 0`（短尺 0.3s 無音 WAV）: 実 `waveOut` 完了（`elapsed_ms = 335`, exit `0`）
  - `speak --device 0`（長尺 6.0s 無音 WAV）＋stdin `"stop\n"`: `stop_elapsed_s = 0.044`, `status = "stopped"`, exit `0`, 残留 `python.exe` 0 件、直後の同 `--device 0` 再再生 `status = "completed"` 成功
  - 不正 WAV および `--device 999`: いずれも exit `1` で拒否

## 3. 進捗台帳・標準スモーク（T3）
- `python3 scripts/migration-progress.py --check --previous <08bed193>`: exit `0`（`受入重み 61.15/67 (91.3%)`、完全受入 `47/67 (70.1%)`、受入済み `185/225`、`T10.04.windows` のみ増分）
- `env -u DISPLAY -u WAYLAND_DISPLAY ./scripts/aidev smoke`: exit `0`（17/17 PASS, 4m39s）
