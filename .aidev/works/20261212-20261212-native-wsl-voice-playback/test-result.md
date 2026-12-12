# 検証結果: 20261212-20261212-native-wsl-voice-playback（T10.04.linux-wsl）

## 対象・固定バイナリー
- 対象 HEAD（作業開始ベース）: `36e642c4`（`main`、製品コード変更なし）
- 実行環境: 実機 WSL2（`WSL_INTEROP`/`WSL_DISTRO_NAME`）+ WSLg（`PULSE_SERVER=unix:/mnt/wslg/PulseServer`、PipeWire + ALSA `aplay`）、導入済み VOICEVOX CORE 0.17.1（`$HOME/.local/share/sodashitsu/voice-core`）
- 固定 release バイナリー SHA-256:
  - `target/release/soda`: `7deb3f2a9a47cd154c588b35d998f15cfd5becfde0d80289247b9c1b3a2c9536`

## 実行記録

### 1. WSL2 + WSLg 音声合成・再生・停止 E2E（AC1 / T1）
- コマンド: `python3 scripts/smoke_wsl_voice_playback.py`
- 結果: **exit 0**
- 観測出力:
  - `WSL2/WSLg audio env: PULSE_SERVER=unix:/mnt/wslg/PulseServer (/mnt/wslg/PulseServer), aplay=/workspaces/sodashitsu-rust/.git/aidev-notification-fixtures/reminders-primary/alsa/usr/bin/aplay`
  - `ok WSL2/WSLg aplay -L devices: ['default', 'null', 'pipewire']`
  - `ok WSL2/WSLg real VOICEVOX CORE \`soda voice speak --device null\``
  - `ok WSL2/WSLg silent WAV playback via live ALSA \`default\` and \`pipewire\``
  - `ok CLI cancels blocked actual players on both signals, reaps them, resumes on the same device, and blocks invalid WAV or absent player`
  - `ok real VOICEVOX WAVE matches 45056 bytes of direct ALSA file/null PCM, including default and invalid device`
  - `PASS: WSL2 + WSLg voice synthesis, playback, and cancellation E2E`

### 2. ドキュメント・台帳・標準スモーク（AC2 / AC3 / AC4）
- `docs/voice-core.md`: WSL2 + WSLg 提供範囲（`T10.04.playback` との区別、`aplay` 必須、`PULSE_SERVER` / PipeWire 経由デバイス `default`/`pipewire`/`null`、`--device` 指定、`SIGINT`/`SIGTERM` 停止と回収、`aplay` 不在時診断、物理スピーカー実鳴動除外・WSLg 非搭載/WSL1 非対応境界）を追記。
- `python3 scripts/migration-progress.py --check --previous /tmp/prev-progress-t1004-wsl.json`: **exit 0**（`OK: 受入重み 58.40/67 (87.2%）、完全受入 47/67 (70.1%)。行内訳: 完全 47、部分 19、未受入 1。段階: 受入済み 164/225 件`）。
- `./scripts/aidev smoke`: **exit 0（17/17 本 PASS）**。
- 独立 `cross` レビュー: **FINDINGS: 0**（隔離・無音 WAV・文書・台帳すべて整合）。
