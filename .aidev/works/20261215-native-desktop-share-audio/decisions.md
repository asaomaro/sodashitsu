# 判断記録: Linux X11 実機デスクトップ共有のシステム音声配信・停止（20261215-native-desktop-share-audio）

## D1: `linux-portal` 非退行のための `--allow-audio` / 環境変数ゲート
- **判断**: `--allow-audio` 引数および `PULSE_SERVER`・`SODA_DESKTOP_AUDIO_SOURCE` 環境変数の転送は `script_name == "linux-x11-helper.py" && gate.admitted.policy.allow_audio` のときだけに限定する。
- **理由**: `linux-portal-helper.py` は未知の CLI 引数を `NativeFailure("unsupported")` で拒否するため、`linux-portal` 経路を完全に非退行に保つ。

## D2: `"SDAU"` バイナリ音声パケットの厳格不変条件
- **判断**: `crates/protocol/src/desktop_view.rs::AudioPacket::encode` で `desktopAudio.ts` と同一の 24 byte ヘッダ（`"SDAU"` + version 1 + `generation >= 1` + `seq >= 1` + 整数 `timestamp_ms <= MAX_SAFE`）と 4 byte 整列 PCM（1..=8192 byte）を強制し、`desktop_share.rs` では `state.audio_enabled() && generation == state.audio_generation()` のパケットのみ配信する。
- **理由**: 停止後や世代交代後の遅延音声チャンク漏洩を防ぎ、既存 Web プロトコルと整合させる。

## D3: `Policy.allowAudio` の既定 `false` と 3 フィールド互換
- **判断**: `Policy` および `SetPolicy` 内の `allowAudio` を `#[serde(default)]` で既定 `false` とし、既存の 3 フィールド設定ファイル・クライアントと互換を保つ。
- **理由**: 既存利用者の設定読み込みや既存の 3 フィールド保存呼び出しを壊さず、明示許可時のみ音声共有を有効化するため。
