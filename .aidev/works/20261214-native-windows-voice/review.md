# レビュー記録: Windows で Python 合成から再生・停止する（T10.04.windows）

## 独立最終レビュー（R1）
- **対象**: `feature/native-windows-voice` vs `main` (`08bed193`)＋T3 更新一式
- **確認項目**:
  - `WorkerGuard` RAII（`stdin` クローズ → `kill` → `wait`）と `WaveOutGuard` RAII（`waveOutOpen` 直後構築、`prepared` フラグ管理、`Drop` で `waveOutReset` → `waveOutUnprepareHeader` → `waveOutClose`）
  - packed `WAVEOUTCAPSW::szPname` のローカル値コピーによる整列安全デコード
  - `ParsedWav::parse`（44B..=32 MiB、RIFF/WAVE/fmt/data、PCM16、1..=2ch、8000..=192000Hz、ブロック整列）、有界 HTTP／ready／再生期限（130s）、ループバック `127.0.0.1` 限定、`audio_recording::validate_out_wav_target` / `save_wav_exclusive` 再利用、終了コード 0/1/2
  - Windows 11 実機 `soda-desktop-voice.exe`（PE `MZ`, SHA-256 `0f5476e3a16376f6509e295d6f0cbf883ab517a1b3277800deb8e80056e1ba0c`）＋実 `C:\Python314\python.exe` スモーク（実 `waveOut` 5 台、`speakers`、`synthesize` 非上書き保護、実再生完了、途中 `stop` 0.044s＋同デバイス再再生、残留 `python.exe` 0 件、不正 WAV / `--device 999` exit 1）
  - 標準 `aidev smoke`（17/17 PASS）・台帳同期（`T10.04.windows` のみ受入、既存 `"note"` 保持）・ドキュメント（VOICEVOX CORE 利用者導入前提・`T10.04.macos` 非対象明記）・レガシー互換非混入
- **指摘**:
  - MUST: 0
  - SHOULD: 0
  - NIT（記録のみ・非ブロッキング）: `decode_chunked` の `size + 2` を `checked_add(2)` にする余地。

FINDINGS: 0
