# 要件定義: ネイティブ窓で録音して確認・保存または停止する（T10.03.audio-recording）

## 目的
ネイティブデスクトップ補助（`crates/desktop-assistant`）で、OS の録音デバイスを列挙し、ネイティブ窓／CLI から録音開始・停止・取消・録音結果の確認（長さ・サンプル数・ピーク値）・非上書き WAV 保存を行えるようにする。Node.js 互換層や初回移行処理は追加しない。

## 対象範囲
- **クロスプラットフォーム録音コア (`crates/desktop-assistant/src/audio_recording.rs`)**:
  - 16 kHz / 16-bit signed LE モノラル PCM WAV エンコーダー（`RIFF`/`WAVE`/`fmt `/`data`）、有界録音長（`200..=60_000` ms、既定 `5_000` ms）、最大 PCM 容量（`1_920_000` バイト）。
  - 既存保護・シンボリックリンク拒否の原子的 WAV 保存（`save_wav_exclusive`: 親ディレクトリ存在・非シンボリックリンク、対象パス非存在・非シンボリックリンク、`OpenOptions::create_new(true)`、Unix は `0600`）。
  - Windows バックエンド（Win32 `winmm` `waveIn*` API、`WaveInGuard` RAII）: 実ハードウェア録音デバイス列挙、実デバイスからの PCM 録音、録音中の即時停止（取得済み PCM を保持して確認・保存）、即時取消（ファイル未作成で破棄）。
  - Linux バックエンド（`arecord` / `ffmpeg` 固定 argv、シェル非経由）: 実録音デバイス列挙、録音開始・子プロセス終了＋回収による停止・取消、録音デバイス／バックエンド不在時の誠実なエラー返却（捏造成功しない）。
- **Linux GTK3 ネイティブ録音窓 (`crates/desktop-assistant/src/linux/recording_window.rs`, `soda-desktop-assistant record [--output PATH]`)**:
  - 窓タイトル `"操舵室の録音"`。AT-SPI で操作可能な `デバイス`・`録音開始`・`停止`・`取消`・`保存`・`閉じる`・状態／確認表示ラベルを備える。
  - 録音中／停止後確認／取消後の状態遷移、既存ファイル非上書き保護、窓終了時の子プロセス回収と終了コード `0`。
- **ネイティブ録音 CLI バイナリー (`crates/desktop-assistant/src/recorder_main.rs`, `soda-desktop-recorder`、Linux / Windows 両ビルド対応)**:
  - `--help`（exit `0`）、`devices`（1 行 JSON で実録音デバイス一覧）、`record [--device INDEX] [--max-ms MS] [--out-wav PATH]`（`--out-wav` 指定時は録音開始前に既存ファイル／シンボリックリンク／親ディレクトリを事前検査し違反時は録音を開始せず即時 exit `1` で拒否、`--out-wav` 省略時はファイル保存せず確認 JSON のみを出力；stdin `"stop\n"` で停止＆確認情報付き保存、stdin `"cancel\n"` で破棄しファイル未作成）。
  - 終了コード境界: `0` 正常完了／停止／取消／`--help`、`2` 不正引数・範囲外入力、`1` デバイス不在・バックエンド未導入・既存ファイル・録音失敗。

## 非対象範囲（明示）
- macOS（AVAudioEngine / CoreAudio 実機検証）。
- 録音データの自動文字起こしや外部クラウド送信。
- 画面取得（`T10.03.*-capture`）・OS 読み上げ（`T10.03.os-speech`）。

## 受け入れ基準（AC）
- [ ] AC1: `crates/desktop-assistant/src/audio_recording.rs`・`crates/desktop-assistant/src/recorder_main.rs`（`soda-desktop-recorder`）・`crates/desktop-assistant/src/linux/recording_window.rs`（`soda-desktop-assistant record`）が Linux / Windows MSVC 双方でビルド・単体テストを通過し、有界録音長・WAV エンコード・既存非上書き＆シンボリックリンク拒否・終了コード `0/1/2`・Win32 `WaveInGuard` RAII を満たすこと。
- [ ] AC2: `scripts/smoke_audio_recording.py` が (1) Windows 11 実機 `soda-desktop-recorder.exe`（PE `MZ`・SHA-256 記録）で `--help` exit `0`・不正引数 exit `2`、`devices` で実 `waveIn` ハードウェアデバイス 1 件以上取得、実録音＋`"stop\n"` 途中停止（停止送信後 5 秒以内に終了・有効 `RIFF`/`WAVE` WAV 保存・サンプル数/長さ/ピーク確認）、既存 WAV パス再実行の上書き拒否（exit `1`・元 SHA-256 不変）、実録音＋`"cancel\n"` 取消（exit `0`・出力ファイル未作成）、および (2) Linux X11（Xvfb `:98`）実 GTK3/AT-SPI 窓 `soda-desktop-assistant record` で窓表示・全操作要素観測・録音開始／停止・取消・既存保護・`"閉じる"` exit `0`・残留子プロセス 0 を確認すること。
- [ ] AC3: `docs/desktop-assistant.md`・`docs/windows-release.md` を更新し、`docs/migration/progress.json` の `T10.03.audio-recording`（`1/7`）のみを `accepted` に同期、`migration-progress.py --check --previous`・`aidev smoke`（17/17）・独立最終レビュー（`FINDINGS: 0`）・`aidev verify --strict` を通過すること。
