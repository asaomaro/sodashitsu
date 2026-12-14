# 設計書: Windows で Python 合成から再生・停止する（T10.04.windows）

## 1. モジュール構成（`crates/desktop-assistant/src/windows_voice.rs`）（AC1）
- **定数**:
  - `MAX_TEXT_BYTES: usize = 4096`
  - `MAX_WAV_BYTES: usize = 32 * 1024 * 1024`（32 MiB）
  - `WORKER_READY_TIMEOUT: Duration = Duration::from_secs(30)`
  - `HTTP_TIMEOUT: Duration = Duration::from_secs(30)`
  - `PLAY_TIMEOUT: Duration = Duration::from_secs(130)`
- **エラーと終了コード**:
  - `VoiceError::Input(&'static str)` → exit `2`
  - `VoiceError::Unavailable(String)` → exit `1`
  - `VoiceError::Failed(String)` → exit `1`
- **WAV 検証・パース (`ParsedWav::parse(bytes: &[u8])`)**:
  - サイズ `44..=MAX_WAV_BYTES`、`RIFF` / `WAVE` マジック一致、チャンク走査で `fmt `（サイズ >= 16, `audio_format == 1` PCM, `channels` 1..=2, `sample_rate` 8000..=192000, `bits_per_sample == 16`, `block_align == channels * 2`, `byte_rate == sample_rate * block_align`）および `data`（非空かつ `data.len() % block_align == 0`）を抽出。不正時は `VoiceError::Failed`（exit `1`）。
- **Python ワーカー管理 (`WorkerGuard`)**:
  - `Profile { python, python_path, assets_dir, runtime_dir, data_dir, core_version }` の全パスを `Path::is_absolute()` 検証し、`assets_dir.join("worker.py")` の存在を確認。
  - `Command::new(&profile.python)` に固定引数 `worker.py --runtime-dir <DIR> --data-dir <DIR> --managed --port 0 --expected-version <VER>` を渡し、`--python-path` 指定時は `PYTHONPATH` へ設定、`stdin(Stdio::piped())`・`stdout(Stdio::piped())`・`stderr(Stdio::null())` で起動。
  - `WorkerGuard` の `Drop` が必ず `stdin` ドロップ → `child.kill()` → `child.wait()` を実行し、いかなる早期リターン・停止・エラーでも残留 Python 子プロセスを 0 に保つ。
  - 1 行目 stdout を最大 4 KiB・30 秒期限で読み取り `{"ready":true,"port":u16,...}`（`port > 0`）を検証。
  - ループバック `127.0.0.1:<port>` へ `TcpStream` による HTTP/1.1 通信（`GET /speakers`、`POST /audio_query?text=<percent_encoded>&speaker=<id>`、`POST /synthesis?speaker=<id>`）を行い、応答サイズを `MAX_WAV_BYTES`（`/speakers`・`/audio_query` は 2 MiB）で制限する。
- **既存保護保存**: `audio_recording::validate_out_wav_target` および `audio_recording::save_wav_exclusive` を再利用（`synthesize --output` はワーカー起動前に事前検査し、既存ファイル／シンボリックリンク／親不在なら即座に exit `1`）。
- **Windows Win32 `waveOut` RAII 再生 (`#[cfg(target_os = "windows")]`)**:
  - `list_output_devices()`: `waveOutGetNumDevs()` + `waveOutGetDevCapsW()`（packed `WAVEOUTCAPSW::szPname` はローカル配列へ値コピーしてから UTF-16 デコード）。0 件時は `VoiceError::Unavailable`（exit `1`）。
  - `WaveOutGuard { handle: HWAVEOUT, header: Box<WAVEHDR>, prepared: bool, _pcm: Box<[u8]> }`: `waveOutOpen` 成功直後に構築し、`Drop` で `waveOutReset` → (`if self.prepared { waveOutUnprepareHeader }`) → `waveOutClose` を必ず実行する（`unsafe` はこの FFI 部に最小限限定）。
  - `play_wav_pcm(wav: &ParsedWav, device_index: Option<u32>, stop: &Arc<AtomicBool>)`: `--device` 省略時は `list_output_devices()` の先頭 `devices[0].index`（`0`）を選択し、指定時は一覧に存在する実デバイス番号のみ許可（範囲外は `VoiceError::Failed` exit `1`）。`waveOutOpen` → `waveOutPrepareHeader`（成功時 `guard.prepared = true`）→ `waveOutWrite` → 20ms ポーリングで `WHDR_DONE`・`stop` フラグ・130 秒期限を監視。`stop` 検知時は即座に `guard` をドロップして `status: "stopped"`（exit `0`）を返し、完了時は `status: "completed"`（exit `0`）、期限超過時は `VoiceError::Failed`（exit `1`）。
  - 非 Windows では `list_output_devices` / `play_wav_pcm` が `VoiceError::Unavailable`（exit `1`）を返す（Linux 再生は既存 `soda voice` が所有）。

## 2. CLI バイナリー（`crates/desktop-assistant/src/voice_main.rs`）（AC1）
- `crates/desktop-assistant/Cargo.toml` へ `[[bin]] name = "soda-desktop-voice" path = "src/voice_main.rs"`（`required-features` なし・Linux/Windows 双方ビルド可能）を追加。
- サブコマンド出力（すべて 1 行 JSON）:
  - `devices`: `{"backend":"windows-waveout","devices":[{"index":0,"name":"..."}]}`
  - `speakers ...`: `{"backend":"windows-waveout"|"unsupported","speakers":<JSON array>}`
  - `synthesize ... --speaker ID --text TEXT --output PATH`: `{"status":"completed","output":"...","bytes":N,"sample_rate":N,"channels":N}`
  - `speak ... --speaker ID --text TEXT [--device INDEX]`: `{"status":"completed"|"stopped","backend":"windows-waveout","device":<選択済み u32 INDEX>,"duration_ms":N,"elapsed_ms":N}`（stdin `"stop\n"` で即時停止）

## 3. Windows 11 実機スモーク（`scripts/smoke_windows_voice.py`）（AC1, AC2）
- Windows 11 実機 `soda-desktop-voice.exe`（PE `MZ`・SHA-256 記録）と実 Windows 11 `C:\Python314\python.exe` を使用:
  1. `--help` exit `0`、不正引数・相対パス・空文字・非数値 `--device abc` で exit `2`。
  2. `devices` で実 `waveOut` 出力デバイス 1 件以上を確認。
  3. Windows 一時ディレクトリへ隔離 `worker.py`（`crates/server/assets/voice-core/worker.py` と同一の CLI 引数・ready JSON・`/speakers`・`/audio_query`・`/synthesis` 契約を実装、入力テキストに応じて短尺 0.3s 無音 PCM WAV・長尺 6.0s 無音 PCM WAV・不正 WAV を返す）を配置し、実 `C:\Python314\python.exe` で以下を検証:
     - `speakers`: JSON 話者一覧取得＋終了後に当該ワーカーマーカーを持つ `python.exe` が 0 件（`Win32_Process` 検査）。
     - `synthesize --output`: 有効 WAV 保存＋同一パス再実行の事前拒否（exit `1`・元 WAV SHA-256 不変）。
     - `speak --device 0`（短尺 0.3s 無音 WAV）: 実 `waveOut` デバイスで `status == "completed"`・exit `0`。
     - `speak --device 0`（長尺 6.0s 無音 WAV）＋0.5s 後 stdin `"stop\n"`: 停止送信後 5 秒以内に `status == "stopped"`・exit `0`・残留 `python.exe` 0 件、さらに直後に同 `--device 0` での再 `speak` が `status == "completed"` で成功すること。
     - 不正 WAV 返却時および `--device 999` 指定時が exit `1` で拒否されること。

## 4. ドキュメント・台帳（AC3）
- `docs/voice-core.md`（Windows 節追記）および `docs/windows-release.md`（`soda-desktop-voice.exe` 行追加）を更新し、VOICEVOX CORE 利用者導入前提および `T10.04.macos` 非対象を明記。
- `docs/migration/progress.json` の `T10.04.windows`（`1/6`）のみ `accepted` に同期し、`docs/migration/progress.md`・親台帳を更新。
