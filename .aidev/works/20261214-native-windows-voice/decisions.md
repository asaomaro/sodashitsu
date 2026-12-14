# 判断記録: Windows で Python 合成から再生・停止する（T10.04.windows）

- **RAII による Python 子プロセス・Win32 `waveOut` 確実解放**: `WorkerGuard` は `Drop` で `stdin` クローズ → `child.kill()` → `child.wait()` を必ず実行し、`WaveOutGuard` は `waveOutOpen` 直後に構築して `Drop` で `waveOutReset` → `if prepared { waveOutUnprepareHeader }` → `waveOutClose` を必ず実行する。これにより停止・エラー・タイムアウトいずれの経路でも残留プロセスやデバイスロックを残さない。
- **既存資産との契約一致**: `crates/server/assets/voice-core/worker.py` と同一の起動引数（`--runtime-dir`, `--data-dir`, `--managed`, `--port 0`, `--expected-version`）・1 行目 ready JSON・ループバック HTTP `/speakers`, `/audio_query`, `/synthesis` 契約を採用した。
- **WAV 厳格検証と既存保護保存の再利用**: `ParsedWav::parse` で `RIFF`/`WAVE`/`fmt `/`data`・PCM16・1..=2ch・8000..=192000Hz・上限 32 MiB・ブロック整列を検証し、保存は `audio_recording::validate_out_wav_target` / `save_wav_exclusive` を再利用した。
- **非対象範囲**: VOICEVOX CORE 本体（DLL・モデル・辞書）の配布同梱および `T10.04.macos` は別範囲として文書化した。
