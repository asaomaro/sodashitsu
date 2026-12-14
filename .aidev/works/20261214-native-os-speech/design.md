# 設計書: OS の音声で読み上げて停止する（T10.03.os-speech）

## 1. モジュール構成（`crates/desktop-assistant`）（AC1）
- **`crates/desktop-assistant/src/os_speech.rs`**（クロスプラットフォーム、unsafe なし）:
  - 定数・既定値: `MAX_TEXT_BYTES = 4096`, `MAX_VOICE_BYTES = 128`, `MIN_RATE = -10`, `MAX_RATE = 10`（既定 `0`）, `MAX_VOLUME = 100`（既定 `100`）, `MIN_TIMEOUT_MS = 1_000`, `MAX_TIMEOUT_MS = 120_000`（既定 `30_000`）。
  - 入力検証（違反時はすべて `SpeechError::Input` → exit `2`）:
    - `text`: 空文字・空白のみ・`> 4096` UTF-8 バイト・`\n`/`\r`/`\t` 以外の制御文字（NUL および C0/C1 制御文字）を拒否。
    - `voice`（任意）: 空文字・`> 128` UTF-8 バイト・全制御文字（`\n`/`\r`/`\t`/NUL を含む）を拒否。
    - `out_wav`（任意）: 空パス・NUL 文字を含むパスを拒否（exit `2`）。実行前検証では親ディレクトリの存在と非シンボリックリンク、出力先パス自身の非存在および非シンボリックリンク（`symlink_metadata` による確認）を検査し、違反時（既存ファイル・シンボリックリンク・親ディレクトリ不在）は `SpeechError::Failed`（exit `1`）で拒否する。PowerShell が書き出す前の原子的保護として既存ファイルには一切上書きせず、合成後に空ファイルが残らないことを検査する。
  - 型:
    - `VoiceInfo { name: String, culture: String, enabled: bool }`
    - `SpeechRequest { text: String, voice: Option<String>, rate: i32, volume: u8, out_wav: Option<PathBuf>, timeout_ms: u64 }` + `SpeechRequest::validate(&self) -> Result<(), SpeechError>`
    - `SpeechError::Input(&'static str)`（exit 2） / `SpeechError::Unavailable(String)`（exit 1） / `SpeechError::Failed(String)`（exit 1）
    - `SpeechOutcome { status: &'static str /* "completed" | "stopped" */, backend: &'static str, voice: Option<String>, out_wav: Option<String>, elapsed_ms: u64 }`
    - `StopFlag`: `Arc<AtomicBool>` により、標準入力監視スレッドからの `"stop"` 行受信またはタイムアウトで実行中の子プロセスを即時終了し `wait()` で回収する。
  - **Windows バックエンド (`#[cfg(target_os = "windows")]`)**:
    - `powershell.exe -NoProfile -NonInteractive -InputFormat None -Command <script>` を使用。
    - ユーザー入力（`text`, `voice`, `out_wav`）は Rust 側で標準 Base64 符号化（`encode_base64`: 追加クレート不要、純 Rust 20 行）してスクリプトへ渡し、PowerShell 側で `[System.Text.Encoding]::UTF8.GetString([System.Convert]::FromBase64String(...))` で復元することでコマンド／引用符注入を構造的に不可能にする。
    - `list_voices()`: `System.Speech.Synthesis.SpeechSynthesizer::GetInstalledVoices()` を JSON 配列で返す。
    - `speak(req, stop)`:
      - `out_wav` 指定時は上記実行前検証（親ディレクトリ存在・非 symlink・出力先非存在/非 symlink）の後に PowerShell で `SetOutputToWaveFile($out)` を実行し、完了後にファイルサイズ > 0 を確認する。未指定時は `SetOutputToDefaultAudioDevice()` で既定オーディオデバイスへ出力する。
      - `SpeechSynthesizer` で任意 `SelectVoice($voice)`、`Rate`、`Volume` を設定して `Speak($text)`。
      - 子プロセスをポーリング（25ms 間隔）し、`stop` フラグ検知または `timeout_ms` 超過時は `child.kill()` + `child.wait()` を確実に実行して `status: "stopped"`（stop 時）または `SpeechError::Failed("speech timed out")`（timeout 時）を返す。
  - **Linux バックエンド (`#[cfg(target_os = "linux")]`)**:
    - `PATH` 上の `spd-say` / `espeak-ng` / `espeak` を順に探索（固定引数配列、シェル非経由）。
    - `--out-wav` は `espeak-ng`/`espeak` の `-w <PATH>` に対応し、`spd-say` のみの環境では `SpeechError::Unavailable("wav output requires espeak-ng or espeak on Linux")`（exit `1`）を返す。
    - いずれも未導入の場合は `SpeechError::Unavailable("no Linux OS speech synthesizer (spd-say/espeak-ng/espeak) is installed")` を返し exit `1`（偽の成功を返さない）。
    - 停止時は `child.kill()` + `child.wait()` に加え、`spd-say` 使用時は `spd-say -C` をベストエフォート発行。
- **`crates/desktop-assistant/src/speech_main.rs`**（`[[bin]] name = "soda-desktop-speech"`, 必須 feature なし・Linux/Windows 双方ビルド可能）:
  - `--help` / `-h`: 使用法を出力し exit `0`。
  - `voices`: 1 行 JSON `{"backend":"...","voices":[...]}` を出力し exit `0`（未導入時は stderr JSON + exit `1`）。
  - `speak --text <TEXT> [--voice <NAME>] [--rate <N>] [--volume <N>] [--out-wav <PATH>] [--timeout-ms <MS>]`:
    - 標準入力が閉じられていない場合はバックグラウンドスレッドで 1 行読み取り、`"stop"`（前後空白除去・大文字小文字無視）を受信したら `StopFlag` を立てる。
    - 完了／停止時に 1 行 JSON `SpeechOutcome` を出力し exit `0`。
- **`crates/desktop-assistant/src/lib.rs` & `main.rs`**:
  - `pub mod os_speech;` を公開し、`soda-desktop-assistant os-speech ...` から同一の `os_speech` 処理を呼び出す。

## 2. 実機スモーク（`scripts/smoke_os_speech.py`）（AC1, AC2）
- Windows 11 実機 `soda-desktop-speech.exe`（PE `MZ`・SHA-256 記録）:
  1. `--help` exit `0`、不正引数／空文字列／範囲外 `--rate 99`／`--volume 101` で exit `2`、存在しない音声名 `--voice NonExistentVoiceXYZ` で exit `1`。
  2. `voices` が 1 行 JSON を返し、`Microsoft Haruka Desktop`（または少なくとも 1 件の有効な実 SAPI 音声）を含むこと。
  3. 実オーディオデバイスで短い日本語テキスト（`テスト`、低音量 `--volume 10 --rate 4`）を読み上げ、`status == "completed"`・exit `0`。
  4. 長文日本語テキストを遅め（`--rate -2`）で読み上げ中に 0.8 秒後 stdin へ `"stop\n"` を送信 → `status == "stopped"`・exit `0`・停止送信後 5 秒以内に終了すること。さらに終了後に PowerShell `Get-CimInstance Win32_Process` で当該マーカー（テスト固有テキストの Base64 断片）を含む `powershell.exe` 子プロセスが 0 件であることを確認する。
  5. `--out-wav <win_temp>\speech.wav` で実日本語 PCM WAV を合成し、`RIFF`/`WAVE` ヘッダー・1000 バイト以上・非無音サンプル（ゼロ以外の PCM データが存在）を確認、さらに同一パスへの再実行が既存保護で exit `1` 拒否され元ファイル SHA-256 が不変であることを確認。
- Linux 側 `target/release/soda-desktop-speech` および `target/release/soda-desktop-assistant os-speech`:
  - `--help` exit `0`、不正引数 exit `2`、`voices` が未導入環境では捏造成功せず exit `1` の構造化 JSON エラーを返すこと（もし `spd-say`/`espeak-ng` が導入されていれば 1 行 JSON 応答を検証）。

## 3. ドキュメント・台帳（AC3）
- `docs/desktop-assistant.md` および `docs/windows-release.md` へ `soda-desktop-speech` の機能・終了コード・非対象範囲（macOS 実機・Linux 未導入環境での明示エラー）を追記。
- `docs/migration/progress.json` の `T10.03.os-speech`（`1/7`）のみ `accepted` に同期し、`docs/migration/progress.md`・親台帳を更新。
