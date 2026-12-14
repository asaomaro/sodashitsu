# 検証結果: ネイティブ窓で録音して確認・保存または停止する（T10.03.audio-recording）

## 1. フォーマット・単体テスト・ビルド（T1）
- **HEAD**: `81c58729`
- **フォーマット**: `rustfmt --edition 2024 --check crates/desktop-assistant/src/{lib,audio_recording,recorder_main,main}.rs crates/desktop-assistant/src/linux/recording_window.rs` → exit `0`
- **Linux 単体テスト＆リリースビルド**:
  - `CARGO_BUILD_JOBS=2 cargo test --release --locked -p sodashitsu-desktop-assistant --features native-ui --lib audio_recording` → exit `0`（3 passed）
  - `CARGO_BUILD_JOBS=2 cargo test --release --locked -p sodashitsu-desktop-assistant --bin soda-desktop-recorder` → exit `0`（1 passed）
  - `CARGO_BUILD_JOBS=2 cargo test --release --locked -p sodashitsu-desktop-assistant --features native-ui --bin soda-desktop-assistant` → exit `0`（14 passed）
  - `CARGO_BUILD_JOBS=2 cargo build --release --locked -p sodashitsu-desktop-assistant --features native-ui --bin soda-desktop-assistant --bin soda-desktop-recorder` → exit `0`
- **Windows MSVC 単体テスト＆リリースビルド** (`x86_64-pc-windows-msvc`, `--target-dir %TEMP%\soda-win-target`):
  - `cargo.exe test --release --locked -p sodashitsu-desktop-assistant --lib audio_recording` → exit `0`（3 passed）
  - `cargo.exe test --release --locked -p sodashitsu-desktop-assistant --bin soda-desktop-recorder` → exit `0`（1 passed）
  - `cargo.exe build --release --locked -p sodashitsu-desktop-assistant --bin soda-desktop-recorder` → exit `0`
  - 生成物: `%TEMP%\soda-win-target\release\soda-desktop-recorder.exe`（PE `MZ` 確認済み, SHA-256 `dbcdf7653dbdf1ac8ace0de163b2b597bd7bddfd78db6fb5909aa55a9af93032` — R1 `WaveInGuard` 修正後再ビルド）

## 2. Windows 11 実機 `waveIn` & Linux X11 実 GTK3/AT-SPI 録音窓スモーク（T2 / R1 修正後再検証）
- **HEAD**: `75f585d6`＋R1 `WaveInGuard` 修正
- **コマンド**: `python3 -m py_compile scripts/smoke_audio_recording.py && env DISPLAY=:98 dbus-run-session -- timeout -k 5 120 /usr/bin/python3 scripts/smoke_audio_recording.py`
- **結果**: exit `0`
- **検証内容**:
  - Windows 11 実機 `soda-desktop-recorder.exe`:
    - `--help` exit `0`、不正引数・範囲外 `--max-ms`・非数値 `--device` exit `2`
    - `devices`: 実ハードウェア 3 台検出（`マイク配列 (Realtek(R) Audio)`, `CABLE Output (VB-Audio Virtual`, `マイク (Steam Streaming Microphone`）
    - 実録音＋`"stop\n"` 途中停止: `stop_elapsed_s = 0.036`, `samples = 9889`, `duration_ms = 618`, 有効 `RIFF`/`WAVE` WAV `19822` バイト（`pcm_bytes = 19778`）
    - 既存 WAV 再実行: 録音開始前に即時 exit `1` 拒否、元 WAV SHA-256 不変
    - 実録音＋`"cancel\n"`: exit `0`（`status = "cancelled"`）、対象 WAV 未作成
  - Linux X11 実 GTK3/AT-SPI 窓（`soda-desktop-assistant record --output <existing_file>`）:
    - 窓 `"操舵室の録音"` と全 7 操作要素を AT-SPI で観測
    - 経路 A: `録音開始` → `停止` → `Reviewing`（`確認:` 表示）→ `保存` 既存上書き拒否（`保存拒否`・元ファイル SHA-256 不変）→ `取消` → `Idle`
    - 経路 B: `録音開始` → `取消` → `Idle`
    - `閉じる` で exit `0`、残留子プロセス 0

## 3. 進捗台帳・標準スモーク（T3）
- `python3 scripts/migration-progress.py --check --previous <497213e0>`: exit `0`（`受入重み 60.98/67 (91.0%)`、完全受入 `47/67 (70.1%)`、受入済み `184/225`、`T10.03.audio-recording` のみ増分）
- `env -u DISPLAY -u WAYLAND_DISPLAY ./scripts/aidev smoke`: exit `0`（17/17 PASS, 4m56s）
