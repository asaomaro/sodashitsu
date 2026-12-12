# タスク分解: WSL2 + WSLg 環境での VOICEVOX 音声合成・再生・停止の正式受入（T10.04.linux-wsl）

## タスク
- [x] T1: `scripts/smoke_wsl_voice_playback.py` の作成と実機 WSL2 + WSLg での実行確認
      AC: AC1
      検証: 既存 `scripts/smoke_voice_alsa_playback.py`（`stop_playback`, `real_playback`, `speak`）・`scripts/smoke_voice_python_worker.py`（`ASSETS`）を再利用して `scripts/smoke_wsl_voice_playback.py` を作成し、実機 WSL2 + WSLg（実 `WSL_INTEROP`/`WSL_DISTRO_NAME`、`PULSE_SERVER=unix:/mnt/wslg/PulseServer`、隔離 `0700`、`umask 077`）で実行して、`aplay -L`（`default`/`pipewire`/`null`）、`stop_playback`（`SIGINT` 130 / `SIGTERM` 143 停止・プロセスグループ全回収・再実行回復・不正 WAV 拒否・`aplay` 不在拒否）、`real_playback`（実 VOICEVOX CORE 0.17.1 WAV 検証・隔離 ALSA 既定/明示デバイス全 PCM 一致・無効デバイス拒否）、および実機 WSLg `soda voice speak --device null` と無音 WAV による `default`/`pipewire` 経路疎通を確認する。
- [x] T2: `docs/voice-core.md` への WSL2 + WSLg 提供範囲および非対応/除外境界の追記
      AC: AC2
      検証: `docs/voice-core.md` に、既検証の Linux ALSA 環境（`T10.04.playback`）との区別、`aplay` 必須、`PULSE_SERVER=unix:/mnt/wslg/PulseServer` / PipeWire 経由の対応デバイス（`default`・`pipewire`・`null`）、`--device` 指定、`SIGINT`/`SIGTERM` 停止とプロセスグループ回収、`aplay` 不在時の診断、物理スピーカー実鳴動の自動検証除外、および WSLg 非搭載環境・WSL1 非対応境界を追記する。
- [x] T3: 標準スモーク（17/17 本）による退行確認
      AC: AC3
      検証: `./scripts/aidev smoke` を実行し 17/17 本全通過を確認する。
- [x] T4: 進捗台帳・親台帳同期、証跡記録、独立レビューおよび着地（ローカルコミット・push・`main` マージ＆push）
      AC: AC4
      検証: `docs/migration/progress.json`（`T10.04.linux-wsl` のみ `accepted`、`note`・重み・残余 `T10.04.windows`/`T10.04.macos` は不変）・`docs/migration/progress.md`・親台帳 `.aidev/works/20261115-native-sodashitsu/tasks.md` を同期し、`python3 scripts/migration-progress.py --check --previous <前回progress.json>` を通過させた上で、`decisions.md`・`test-result.md` を記録し、独立 cross レビュー・fresh final レビュー通過後に着地する。

## 変更箇所と検証の対応
| 変更箇所 | 壊れ得る利用操作 | 確認する試験 |
| --- | --- | --- |
| `scripts/smoke_wsl_voice_playback.py` | WSL2 + WSLg 上の `soda voice synthesize`/`speak`・停止・回収・デバイス境界 | `python3 scripts/smoke_wsl_voice_playback.py` |
| `docs/voice-core.md`・`docs/migration/progress.{json,md}`・親台帳 | WSL2 + WSLg 音声提供範囲仕様・進捗集計・ベースライン定義整合 | `python3 scripts/migration-progress.py --check --previous <prev>`、`./scripts/aidev smoke` |
