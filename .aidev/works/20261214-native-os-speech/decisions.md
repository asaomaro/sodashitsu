# 判断記録: OS の音声で読み上げて停止する（T10.03.os-speech）

- **シェル注入の構造的排除**: Windows SAPI 呼出では `powershell.exe -NoProfile -NonInteractive -InputFormat None -Command` を使用しつつ、ユーザー入力（`text`, `voice`, `out_wav`）を Rust 側の純 RFC 4648 Base64 エンコーダーで符号化して渡し、PowerShell 側で `FromBase64String` 復元することで、引用符・コマンド注入を構造的に不可能にした。`unsafe` コードは一切追加していない。
- **既存ファイル保護と途中停止クリーンアップ**: `--out-wav` は事前検査（親ディレクトリ存在・非シンボリックリンク、対象パス非存在・非シンボリックリンク）で既存上書きを exit `1` で拒否し、停止・失敗・0 バイト出力時は未完ファイルを削除する。
- **Linux 未導入環境での誠実な境界**: `espeak-ng` / `espeak` / `spd-say` が未導入の Linux 環境では、捏造成功せず `backend_unavailable`（exit `1`・構造化 JSON）を返すことを両入口（`soda-desktop-speech`・`soda-desktop-assistant os-speech`）で確認した。
- **非対象範囲**: macOS 実機（`say`）、Python VOICEVOX（`T10.04.*`）、録音（`T10.03.audio-recording`）は別範囲として文書化した。
