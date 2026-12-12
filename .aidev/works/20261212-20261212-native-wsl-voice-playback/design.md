# 仕様策定: WSL2 + WSLg 環境での VOICEVOX 音声合成・再生・停止の正式受入（T10.04.linux-wsl）

## 1. 方針と既存実装の再利用
- 製品コード（`crates/server/src/runtime/voice/player.rs` 等）は既に `PULSE_SERVER`・`PIPEWIRE_RUNTIME_DIR`・`ALSA_CONFIG_PATH` を `aplay` へ引き継ぎ、プロセスグループ（`process_group(0)`）単位で停止・回収する実装を備えているため、固定 release バイナリー `target/release/soda` の変更は前提としない（実機検証で不具合が発覚した場合のみ最小修正する）。
- 既存 `scripts/smoke_voice_alsa_playback.py`（`real_playback`, `stop_playback`, `speak`）と `scripts/smoke_voice_python_worker.py`（`ASSETS`）を再利用し、WSL2 + WSLg 実機固有の前提確認および WSLg 出力経路疎通を追加した `scripts/smoke_wsl_voice_playback.py` を作成する（実 VOICEVOX 合成 WAV の `validate_wav` 検証は `real_playback` 内部で実行する）。

## 2. 検証設計（`scripts/smoke_wsl_voice_playback.py`）
- **前提・隔離**:
  - `os.umask(0o077)`、作業ルート（`0700`）を使用。
  - 実機 WSL2 証明として `WSL_INTEROP` または `WSL_DISTRO_NAME` の存在を確認する。
  - 実機 WSLg 証明として `PULSE_SERVER` が設定され、`unix:` プレフィックス除去後のパス（例: `/mnt/wslg/PulseServer`）が UNIX ソケット（`Path.is_socket()`）として存在することを確認する。
  - `SODA_TEST_APLAY`（未設定時は `shutil.which("aplay")` または `.git/aidev-notification-fixtures/reminders-primary/alsa/usr/bin/aplay`）で実 `aplay` バイナリーを解決し、`SODA_TEST_VOICE_HOME`（未設定時は `$HOME/.local/share/sodashitsu/voice-core`）で導入済み VOICEVOX CORE 0.17.1 を参照する。
- **検証ステップ**:
  1. **ALSA デバイス列挙**: 解決済み `aplay` に対して `aplay -L` を実 WSLg 環境（`ALSA_CONFIG_PATH` を環境から除去、実 `PULSE_SERVER` 保持）で実行し、exit `0` かつ `default`・`pipewire`・`null` が列挙されることを確認する。
  2. **停止・回収・境界検証（`stop_playback` 再利用）**: 呼出前に `(root / "SIGINT")` と `(root / "SIGTERM")` を `0700` で作成した上で `stop_playback(soda, root)` を実行し、ブロックされた実再生プロセスへの `SIGINT`（exit `130`）・`SIGTERM`（exit `143`）停止、親・孫プロセス全回収、同デバイスでの再実行回復、不正 WAV 拒否（exit `1`）、`aplay` 不在時の exit `1`（`"could not start ALSA playback"`）を確認する。
  3. **実 VOICEVOX CORE 合成＋隔離 ALSA 全 PCM 一致（`real_playback` 再利用）**: 実 VOICEVOX CORE 0.17.1 による `soda voice synthesize` の 24kHz 16-bit PCM WAV 検証（`real_playback` 内部の `validate_wav`）、隔離 ALSA `file/null` での `--device capture` および既定デバイス `None` の全 PCM バイト一致、存在しないデバイス `--device soda-device-that-does-not-exist` の exit `1`（`"Check the output device"`）拒否を確認する。
  4. **実機 WSLg 出力デバイス疎通**:
     - `soda voice speak --device null` を実 VOICEVOX CORE 0.17.1（隔離 `--data-dir` を `root / "wslg-null-state"` に設定）＋解決済み `aplay` へのシンボリックリンクを含む一時ディレクトリを先頭に置いた `PATH`（`ALSA_CONFIG_PATH` 除去、実 `PULSE_SERVER` 保持）で実行し、exit `0`・`stdout` 空を確認する。
     - 物理スピーカーから音を出さずに WSLg 既定/PipeWire 経路を検証するため、0.1 秒の無音 WAV（24kHz・16-bit・mono・2400 フレーム・全サンプル `0` であることをヘッダおよび全フレーム検査で確認）を生成し、解決済み `aplay -q -D default` および `aplay -q -D pipewire`（実 `PULSE_SERVER` 保持、`ALSA_CONFIG_PATH` 除去）へ標準入力から渡して双方 exit `0`・`stderr` 空で完了することを確認する。
- **除外・非対応境界**:
  - 既検証の Linux ALSA 環境（`T10.04.playback`）とは区別し、物理スピーカーでの実音声鳴動の自動検証、WSLg 非搭載環境（WSL1 や `/mnt/wslg/PulseServer` 不在の WSL2）、未検証のその他 Linux ディストリビューション、WSL 上のデスクトップ GUI 音声経路、および残余 `T10.04.windows`/`T10.04.macos` は本 work の対象外（残差または非対応境界）とする。

## 3. ドキュメント・スモーク・台帳更新
- `docs/voice-core.md`: WSL2 + WSLg 節を追加し、既検証の Linux ALSA 環境（`T10.04.playback`）との区別、`aplay` 必須、`PULSE_SERVER=unix:/mnt/wslg/PulseServer` / PipeWire 経由の対応デバイス（`default`・`pipewire`・`null`）、`--device` 指定、`SIGINT`/`SIGTERM` 停止とプロセスグループ回収、`aplay` 不在時の診断、物理スピーカー実鳴動の自動検証除外および WSLg 非搭載環境・WSL1 非対応境界を明記する。
- `./scripts/aidev smoke`（17/17 本）を実行して退行なしを確認する。
- `docs/migration/progress.json`（`T10.04.linux-wsl` のみ `accepted`、`note`・重み・残余 `T10.04.windows`/`T10.04.macos` は不変）・`docs/migration/progress.md`・親台帳 `.aidev/works/20261115-native-sodashitsu/tasks.md` を同期し、`python3 scripts/migration-progress.py --check --previous <前回progress.json>` を通過させる。

## AC 対応
- AC1: `scripts/smoke_wsl_voice_playback.py` の実機 WSL2 + WSLg 実行（前提確認・`aplay -L`・`stop_playback`・`real_playback`・実機 WSLg `--device null` ＆無音 WAV による `default`/`pipewire` 疎通）
- AC2: `docs/voice-core.md` への WSL2 + WSLg 提供範囲・非対応/除外境界の追記
- AC3: `./scripts/aidev smoke`（17/17 本）全通過
- AC4: `docs/migration/progress.{json,md}`・親 `tasks.md` 同期と `python3 scripts/migration-progress.py --check --previous` 通過
