# 要件定義: WSL2 + WSLg 環境での VOICEVOX 音声合成・再生・停止の正式受入（T10.04.linux-wsl）

## 目的
`docs/migration/progress.json` の未受入段階 `T10.04.linux-wsl`（追加 Linux 環境と WSL で合成・再生する: 対応デバイス、出力と停止の提供範囲を検証）について、実機 WSL2 + WSLg 環境（`WSL_INTEROP`/`WSL_DISTRO_NAME`、`PULSE_SERVER=unix:/mnt/wslg/PulseServer`、PipeWire + ALSA `aplay`）上で、固定 release バイナリー `target/release/soda` と実 VOICEVOX CORE 0.17.1（`crates/server/assets/voice-core` + 導入済み CORE runtime/python）を用いて、音声合成（WAV 検証・Python ワーカー回収）、実 ALSA/PipeWire 再生（既定・明示デバイス・WSLg 出力経路・無効デバイス拒否・`aplay` 不在時拒否）、再生中停止（`SIGINT`/`SIGTERM` による終了コード 130/143・プロセスグループ全回収・同デバイス再実行）を実機確認し、`docs/voice-core.md` へ WSL2 + WSLg 提供範囲を明記して正式受入する。

## スコープ
- 対象:
  1. **WSL2 + WSLg 実機音声合成・再生・停止検証スクリプト `scripts/smoke_wsl_voice_playback.py` の作成・実行**（実 `WSL_INTEROP`/`WSL_DISTRO_NAME` および `PULSE_SERVER=unix:/mnt/wslg/PulseServer` が存在する WSL2 実機上、隔離 `0700`・`umask 077` で実行）:
     - **実環境前提確認**: `WSL_INTEROP` または `WSL_DISTRO_NAME` の存在、`PULSE_SERVER` のソケット存在、`aplay -L` による WSL2 上の ALSA デバイス（`default` / `pipewire` / `null`）列挙を確認する。
     - **実 VOICEVOX CORE 合成＋ALSA PCM 一致・デバイス境界検証**（既存 `scripts/smoke_voice_alsa_playback.py` の `stop_playback` / `real_playback` を再利用）:
       - 実 VOICEVOX CORE 0.17.1 による `soda voice synthesize` の 24kHz 16-bit PCM WAV 生成と Python ワーカー回収。
       - 隔離 ALSA `file/null` 出力での `soda voice speak`（明示 `--device capture`、既定デバイス `None`）の全 PCM バイト一致、および存在しないデバイス `--device soda-device-that-does-not-exist` の exit `1`（`"Check the output device"`）拒否。
       - ブロックされた実再生プロセスへの `SIGINT`（exit `130`）・`SIGTERM`（exit `143`）による停止・子プロセスグループ全回収・同デバイス再実行回復・不正 WAV 拒否・`aplay` 不在時の exit `1`（`"could not start ALSA playback"`）拒否。
     - **実機 WSLg 出力デバイス検証**:
       - 実 `PULSE_SERVER` / PipeWire 環境下で、実 `soda voice speak` が `--device null`（無音出力）で exit `0` かつ `stdout` 空で完了し、あわせて実機 WSLg 既定/PipeWire 経路（`--device default` および `--device pipewire`）へ無音 WAV を流した実 `aplay -q` がエラーなく完了することを確認する（利用者のスピーカーへ音声を出さないため、実 VOICEVOX 音声の既定/PipeWire 鳴動ではなく無音 WAV で WSLg 既定/PipeWire 経路疎通を検証する）。
  2. **文書・スモーク・台帳同期**:
     - `docs/voice-core.md` に WSL2 + WSLg 環境での音声合成・再生の提供範囲（既検証の Linux ALSA 環境 `T10.04.playback` との区別、`aplay` 必須、`PULSE_SERVER=unix:/mnt/wslg/PulseServer` / PipeWire 経由の ALSA デバイス `default`・`pipewire`・`null`、`--device` 指定、`SIGINT`/`SIGTERM` 停止とプロセスグループ回収、`aplay` 不在時の診断、物理スピーカー実鳴動の自動検証除外および WSLg 非搭載環境・WSL1 非対応境界）を追記する。
     - `./scripts/aidev smoke`（17/17 本）が全通過することを確認する。
     - `docs/migration/progress.json`（`T10.04.linux-wsl` のみ `accepted`、`T10.04.windows`/`T10.04.macos` およびベースライン定義は不変）・`docs/migration/progress.md`・親台帳 `.aidev/works/20261115-native-sodashitsu/tasks.md` を同期し、`python3 scripts/migration-progress.py --check --previous <前回progress.json>` を通過させる。
- 非対象（残差・非対応境界として明記）:
  - 既検証の Linux ALSA 環境（`T10.04.playback`）とは区別し、本 work は実機 WSL2 + WSLg（`PULSE_SERVER=unix:/mnt/wslg/PulseServer` + PipeWire/ALSA `aplay`）の CLI 合成・再生・停止を対象とする。
  - 非対応／除外境界: 物理スピーカーでの実音声鳴動の自動検証（無音 WAV での WSLg `default`/`pipewire` 経路疎通まで）、WSLg 非搭載環境（WSL1 や `/mnt/wslg/PulseServer` 不在の WSL2）、未検証のその他 Linux ディストリビューション、WSL 上のデスクトップ GUI 音声経路。
  - `T10.04.windows`（Windows 実機音声）、`T10.04.macos`（対象外: 実機なし）は `remaining` を維持する。
  - Node 初回移行・旧互換コードは持ち込まない。製品コードの変更は WSL 固有不具合が発覚した場合のみ最小修正とする。

## 受け入れ基準
- [x] AC1: 実機 WSL2 + WSLg（実 `WSL_INTEROP`/`WSL_DISTRO_NAME`、`PULSE_SERVER=unix:/mnt/wslg/PulseServer`、隔離 `0700`、`umask 077`）上で `scripts/smoke_wsl_voice_playback.py` が成功し、ALSA デバイス列挙（`default`/`pipewire`/`null`）、実 VOICEVOX CORE 0.17.1 合成 WAV 検証、隔離 ALSA での既定/明示デバイス全 PCM 一致、無効デバイス拒否（exit `1`）、ブロック再生の `SIGINT`（130）/`SIGTERM`（143）停止・プロセスグループ全回収・再実行回復・不正 WAV 拒否・`aplay` 不在拒否（exit `1`）、および実機 WSLg での `soda voice speak --device null` と無音 WAV による `default`/`pipewire` 経路疎通をすべて確認できる。
- [x] AC2: `docs/voice-core.md` に WSL2 + WSLg での提供範囲（既検証の Linux ALSA 環境 `T10.04.playback` との区別、必要パッケージ `aplay`、`PULSE_SERVER=unix:/mnt/wslg/PulseServer` / PipeWire 経由の対応デバイス `default`/`pipewire`/`null`、`--device` 指定、`SIGINT`/`SIGTERM` 停止とプロセスグループ回収、`aplay` 不在時の診断、物理スピーカー実鳴動の自動検証除外および WSLg 非搭載環境・WSL1 非対応境界）を明記する。
- [x] AC3: `./scripts/aidev smoke`（17/17 本）が全通過する。
- [x] AC4: `docs/migration/progress.json`（`T10.04.linux-wsl` のみ `accepted`、残余 `T10.04.*` とベースライン定義不変）・`docs/migration/progress.md`・親台帳 `.aidev/works/20261115-native-sodashitsu/tasks.md` を同期し、`python3 scripts/migration-progress.py --check --previous <前回progress.json>` を通過する。
