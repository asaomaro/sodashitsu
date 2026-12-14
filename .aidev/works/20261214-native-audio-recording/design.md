# 設計書: ネイティブ窓で録音して確認・保存または停止する（T10.03.audio-recording）

## 1. 録音コア（`crates/desktop-assistant/src/audio_recording.rs`）（AC1）
- **定数・形式**:
  - `SAMPLE_RATE: u32 = 16_000`, `CHANNELS: u16 = 1`, `BITS_PER_SAMPLE: u16 = 16`
  - `MIN_DURATION_MS: u64 = 200`, `MAX_DURATION_MS: u64 = 60_000`, `DEFAULT_DURATION_MS: u64 = 5_000`
  - `MAX_PCM_BYTES: usize = (SAMPLE_RATE as usize) * 2 * (MAX_DURATION_MS as usize / 1000)`（`1_920_000` バイト）
- **エラーと終了コード**:
  - `RecordError::Input(&'static str)` → exit `2`（不正引数・範囲外 `--max-ms`・非数値 `--device`・空／NUL パス）
  - `RecordError::Unavailable(String)` → exit `1`（録音ツール／デバイス不在・非対応 OS）
  - `RecordError::Failed(String)` → exit `1`（既存ファイル・シンボリックリンク・親ディレクトリ不在・録音 I/O 失敗）
- **WAV エンコード＆統計**:
  - `RecordingBuffer { pcm_bytes: Vec<u8> }`: 16-bit signed LE サンプル数（`samples`）・`duration_ms`・`peak_abs`（0..=32768）を計算する `summary() -> RecordingSummary`。
  - `encode_wav_pcm16_mono(pcm: &[u8]) -> Result<Vec<u8>, RecordError>`: 偶数バイトかつ `<= MAX_PCM_BYTES` を検証し、44 バイト標準 `RIFF`/`WAVE`/`fmt `/`data` ヘッダー＋PCM を生成。
- **既存保護・シンボリックリンク拒否保存 (`validate_out_wav_target` & `save_wav_exclusive`)**:
  - 対象パスが空または NUL を含む場合は `RecordError::Input`（exit `2`）。
  - `Path::parent()` が `None` または空（相対単一ファイル名 `"out.wav"` 等）の場合は親ディレクトリを `"."` として扱う。
  - 親ディレクトリが `symlink_metadata` で存在・非 symlink・実ディレクトリであることを検査し、対象パス自身が `symlink_metadata` で `NotFound` であることを確認する（`validate_out_wav_target`）。`save_wav_exclusive` はこの事前検査後に `OpenOptions::new().write(true).create_new(true)`（Unix では `.mode(0o600)`）で原子的に作成・書き込み・`sync_all()` する。違反・既存時は `RecordError::Failed`（exit `1`）。
- **デバイス表現**:
  - `DeviceInfo { index: u32, id: String, name: String, backend: &'static str }`。Windows / Linux 双方で `list_devices()` の列挙順 `0, 1, ...` を `index: u32` とし、`--device INDEX` は全 OS 共通で 0 始まりの数値インデックス（非数値は exit `2`、範囲外は exit `1`）で指定する。
- **Windows バックエンド (`#[cfg(target_os = "windows")]`, `windows-sys = "=0.61.2"` feature `"Win32_Media_Audio"`)**:
  - `list_devices()`: `waveInGetNumDevs()` + `waveInGetDevCapsW()` で実録音デバイス一覧を返す（0 件時は `RecordError::Unavailable`）。
  - `record_pcm(device_index: Option<u32>, max_duration: Duration, control: &RecordControl)`:
    - `WAVEFORMATEX`（`WAVE_FORMAT_PCM`, 1ch, 16000Hz, 16-bit）で `waveInOpen`（`CALLBACK_NULL`）し、RAII `WaveInGuard` が `Drop` 時に必ず `waveInReset` + `waveInUnprepareHeader` + `waveInClose` を実行する。
    - 100ms 単位（3200 バイト）の複数 `WAVEHDR` バッファを準備・投入し、`waveInStart` 後に 20ms ポーリングで `WHDR_DONE` 済みバッファを `Vec<u8>` へ回収して再投入する。
    - `control` が `Stop` になったら `waveInStop` / `waveInReset` で完了済みデータを回収し `RecordOutcome::Stopped(RecordingBuffer)` を返す。`Cancel` なら即座に停止しバッファを破棄して `RecordOutcome::Cancelled` を返す。`max_duration` 到達時は `RecordOutcome::Completed(RecordingBuffer)` を返す。
    - `unsafe` は `audio_recording.rs` 内の Windows `winmm` FFI 呼び出し部のみに最小限で閉じ込める。
- **Linux バックエンド (`#[cfg(target_os = "linux")]`)**:
  - `list_devices()`: `PATH` 上の `arecord` / `ffmpeg` と `PULSE_SERVER` / `/dev/snd` の有無を検査し、利用可能なデバイス（例: `index: 0, id: "pulse:default"` または `"alsa:default"`）を列挙。録音ツール不在時は必ず `RecordError::Unavailable`（exit `1`）を返す。
  - `record_pcm(...)`: `list_devices()` から `device_index.unwrap_or(0)` のデバイスを選択し、`ffmpeg -loglevel error -f pulse -i <dev> -ac 1 -ar 16000 -f s16le pipe:1`（または `arecord -q -f S16_LE -c 1 -r 16000 -t raw`）を固定 argv で起動。stdout から最大 `MAX_PCM_BYTES` まで別スレッド読取しつつ `Stop`/`Cancel`/期限で子プロセスを確実に `kill()` + `wait()` で回収する。

## 2. Linux GTK3 ネイティブ録音窓 & 共通録音 CLI（AC1, AC2）
- **`crates/desktop-assistant/src/linux/recording_window.rs`** (`soda-desktop-assistant record [--output PATH]`):
  - 窓タイトル: `"操舵室の録音"`。
  - AT-SPI 要素: `デバイス`（`ComboBoxText`）、`録音開始`、`停止`、`取消`、`保存`、`閉じる`、状態ラベル（`"録音状態"`）、確認ラベル（`"録音確認"`）。
  - 状態遷移:
    - `Idle` → `録音開始` → `Recording`（バックグラウンドスレッドで `record_pcm` 実行）
    - `Recording` → `停止` → `Reviewing`（サンプル数・長さ・ピークを表示し `保存` を有効化）
    - `Recording` または `Reviewing` → `取消` → `Idle`（録音中なら `Cancel` で子回収・バッファ破棄しファイル未作成）
    - `Reviewing` → `保存` → `--output` 指定パス（未指定時は `FileChooserNative`）へ `save_wav_exclusive` を実行。既存ファイル／シンボリックリンク時はエラーを状態ラベルに表示して元ファイルを保護し、`Reviewing` に留まる。保存成功時は状態ラベルへ保存完了を表示して `Idle` へ戻る。
    - `閉じる` または `delete-event` で録音中なら `Cancel`＋スレッド合流後に exit `0`。
- **`crates/desktop-assistant/src/recorder_main.rs`** (`[[bin]] name = "soda-desktop-recorder"`, `required-features` なし・Linux/Windows 双方ビルド可能):
  - `Cargo.toml` の `[target.'cfg(target_os = "windows")'.dependencies]` で `windows-sys = "=0.61.2"` の `optional = true` を外して features に `"Win32_Media_Audio"` を追加し、`[features]` の `native-webview` および `native-windows-capture` から `"dep:windows-sys"` を除去する。
  - サブコマンドと出力 JSON スキーマ:
    - `--help`: 使用法を表示し exit `0`。
    - `devices`: 1 行 JSON `{"backend":"...","devices":[{"index":0,"id":"...","name":"...","backend":"..."}]}` を出力し exit `0`（不在時は stderr JSON + exit `1`）。
    - `record [--device INDEX] [--max-ms MS] [--out-wav PATH]`:
      - `--out-wav` 指定時は録音開始前に `validate_out_wav_target` を実行し、既存ファイル／シンボリックリンク／親不在なら録音を開始せず即時 exit `1`。
      - 録音完了（`status: "completed"`）または stdin `"stop\n"` による停止（`status: "stopped"`）時、`--out-wav` が指定されていれば `save_wav_exclusive` で保存し、`{"status":"completed"|"stopped","backend":"...","samples":N,"duration_ms":N,"peak_abs":N,"out_wav":"..."(省略時はキーなし)}` を 1 行 JSON 出力して exit `0`。
      - stdin `"cancel\n"` による取消時はファイルを作成せず `{"status":"cancelled","backend":"..."}` を 1 行 JSON 出力して exit `0`。

## 3. 実機スモーク（`scripts/smoke_audio_recording.py`）（AC1, AC2）
- **Windows 11 実機 `soda-desktop-recorder.exe`（PE `MZ`・SHA-256 記録）**:
  1. `--help` exit `0`、不正引数／範囲外 `--max-ms 50`／`--max-ms 999999`／非数値 `--device abc` で exit `2`。
  2. `devices` が 1 行 JSON で 1 件以上の実 `waveIn` デバイスを返すこと。
  3. 実デバイス録音＋0.8 秒後 stdin `"stop\n"` → 停止送信後 5 秒以内に exit `0`（`status == "stopped"`、`samples > 0`、`duration_ms > 0`）、指定 `--out-wav` が有効な `RIFF`/`WAVE` ヘッダーかつサイズ > 44 バイトであること。
  4. 同一 `--out-wav` パスへの再実行が事前検査により録音開始せず即時 exit `1` で拒否され、元 WAV の SHA-256 が不変であること。
  5. 実デバイス録音＋0.5 秒後 stdin `"cancel\n"` → exit `0`（`status == "cancelled"`）かつ指定 `--out-wav` パスにファイルが作成されないこと。
- **Linux X11 実 GTK3/AT-SPI 窓（`DISPLAY=:98 dbus-run-session`）**:
  1. 既存ファイル `<existing_file>` を用意し、`soda-desktop-assistant record --output <existing_file>` を起動して窓 `"操舵室の録音"` と全操作要素（`録音開始`, `停止`, `取消`, `保存`, `閉じる`, `録音状態`, `録音確認`）を AT-SPI で観測。
  2. 経路 A（録音開始 → 停止 → 確認 → 既存保護保存拒否 → 取消）: `録音開始` → `停止` で確認状態（`Reviewing`）へ遷移することを確認し、`保存` クリック時に既存ファイル上書き拒否エラーが表示され `<existing_file>` の SHA-256 が不変であることを確認した後、`取消` で待機状態（`Idle`）へ戻ることを確認。
  3. 経路 B（録音開始 → 録音中取消）: 再度 `録音開始` → `取消` で待機状態へ安全に戻ることを確認。
  4. `閉じる` クリックで exit `0` 終了し、当該プロセス由来の残留子プロセス（`ffmpeg`/`arecord`）が 0 であることを確認。

## 4. ドキュメント・台帳（AC3）
- `docs/desktop-assistant.md` および `docs/windows-release.md` へ録音窓・`soda-desktop-recorder` の提供範囲・非対象範囲（macOS 等）を追記。
- `docs/migration/progress.json` の `T10.03.audio-recording`（`1/7`）のみ `accepted` に同期し、`docs/migration/progress.md`・親台帳を更新。
