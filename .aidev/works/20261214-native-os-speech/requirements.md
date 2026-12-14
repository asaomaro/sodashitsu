# 要件定義: OS の音声で読み上げて停止する（T10.03.os-speech）

## 目的
ネイティブデスクトップ補助（`crates/desktop-assistant`）で、OS 標準の音声合成エンジンを用いた音声一覧取得・日本語／英語テキスト読み上げ・再生中の即時停止を提供する。Node.js 互換層や初回移行処理は追加しない。

## 対象範囲
- **クロスプラットフォーム OS 音声合成コア (`crates/desktop-assistant/src/os_speech.rs`)**:
  - 有界入力検証（本文 1..=4096 UTF-8 バイト・NUL／不正制御文字拒否、音声名 1..=128 バイト、速度 `-10..=10`、音量 `0..=100`、期限 `1000..=120000` ms、任意 WAV 出力パスのシンボリックリンク・既存保護／非空検査）。
  - Windows バックエンド: Windows 11 実機 SAPI（`System.Speech.Synthesis.SpeechSynthesizer`）による音声一覧取得・既定オーディオデバイスへの実読み上げ・WAV ファイル合成出力・読み上げ中の即時停止（子プロセス終了＋回収）。
  - Linux バックエンド: 利用可能な OS 音声合成器（`spd-say` / `espeak-ng` / `espeak`）の検出・音声一覧・読み上げ・停止、および未導入環境での明確な未対応／未導入エラー返却（捏造成功しない）。
- **ネイティブ CLI エントリ (`soda-desktop-speech` バイナリー、Linux/Windows 両対応)**:
  - `voices`: 利用可能音声一覧を 1 行 JSON で出力。
  - `speak --text <TEXT> [--voice <NAME>] [--rate <N>] [--volume <N>] [--out-wav <PATH>] [--timeout-ms <MS>]`: 読み上げ完了時は exit `0` + `{"status":"completed",...}`、標準入力 `"stop\n"` または中断要求による途中停止時は exit `0` + `{"status":"stopped",...}`（残留子プロセス 0）。
  - 終了コード境界: `0` 正常完了／`--help`／正常停止、`2` 不正引数・範囲外入力、`1` バックエンド未導入・存在しない音声名・実行失敗。
- **Linux `soda-desktop-assistant` からの呼出導線**:
  - `soda-desktop-assistant os-speech ...` サブコマンドで同一コアを呼び出せること。

## 非対象範囲（明示）
- macOS（`say` 実機検証）および Linux 実機での音声合成エンジン新規 apt 導入（未導入環境では未導入エラーを誠実に返すことまでを検証対象とする）。
- Python VOICEVOX 音声合成（`T10.04.*` は別範囲）。
- 録音機能（`T10.03.audio-recording` は別範囲）。

## 受け入れ基準（AC）
- [ ] AC1: `crates/desktop-assistant/src/os_speech.rs`・`soda-desktop-speech`（Linux / Windows MSVC 双方ビルド・単体テスト通過）・Linux `soda-desktop-assistant os-speech` 導線（Linux ビルド・単体テスト通過）が有界入力検証・終了コード `0/1/2`・安全エンコード（シェル注入なし）・停止時の子プロセス回収を満たすこと。
- [ ] AC2: `scripts/smoke_os_speech.py` が Windows 11 実機 `soda-desktop-speech.exe`（PE `MZ`・SHA-256 記録）で (1) `--help` exit `0`・不正引数 exit `2`・存在しない音声名 exit `1`、(2) `voices` で実インストール済み SAPI 音声（`Microsoft Haruka Desktop` 等）取得、(3) 実オーディオデバイスでの日本語読み上げ完了、(4) 長文読み上げ中の `"stop\n"` 即時停止（`status == "stopped"`・停止送信後 5 秒以内に終了・SAPI 子プロセスの残留 0）、(5) `--out-wav` での非無音 PCM WAV 出力と既存ファイル非上書き保護、および Linux 側 `soda-desktop-speech` と `soda-desktop-assistant os-speech` の境界・未導入時の誠実な失敗を確認すること。
- [ ] AC3: `docs/desktop-assistant.md` と `docs/windows-release.md` を更新し、`docs/migration/progress.json` の `T10.03.os-speech`（`1/7`）のみを `accepted` に同期、`migration-progress.py --check --previous`・`aidev smoke`（17/17）・独立最終レビュー（`FINDINGS: 0`）・`aidev verify --strict` を通過すること。
