# 意思決定記録: 20261212-20261212-native-wsl-voice-playback（T10.04.linux-wsl）

## D1: 製品コード変更なしで固定 release バイナリー `target/release/soda` を検証
- **決定**: `crates/server/src/runtime/voice/player.rs` が既に `PULSE_SERVER`・`PIPEWIRE_RUNTIME_DIR`・`ALSA_CONFIG_PATH` を `aplay` へ引き継ぎ、プロセスグループ（`process_group(0)`）で停止・回収するため、製品コードを変更せず固定 release バイナリー `target/release/soda`（SHA-256: `7deb3f2a9a47cd154c588b35d998f15cfd5becfde0d80289247b9c1b3a2c9536`）で実機検証を行った。
- **理由**: 実機 WSL2 + WSLg（`PULSE_SERVER=unix:/mnt/wslg/PulseServer` + PipeWire ALSA `default`/`pipewire`/`null`）で全項目が初回通過したため、不要な再ビルドを行わなかった。

## D2: 物理スピーカー非鳴動の原則
- **決定**: 実機 WSLg の `default` / `pipewire` 出力経路の疎通は、ヘッダ（24kHz・16-bit・mono・2400 フレーム）および全サンプル `0` を検証した 0.1 秒無音 WAV で確認し、実 VOICEVOX 合成音声の再生は隔離 ALSA `file/null` 全 PCM 照合（45,056 バイト）および実機 WSLg `--device null` で確認した。
- **理由**: 自動検証で利用者の物理スピーカーから音声を鳴らさないため。

## D3: 残余段階の扱い
- **決定**: `T10.04.linux-wsl` のみ `accepted` とし、`T10.04.windows`・`T10.04.macos` は `remaining` を維持する。
