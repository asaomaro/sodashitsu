# 要件定義: Windows で Python 合成から再生・停止する（T10.04.windows）

## 目的
Windows 11（`x86_64-pc-windows-msvc`）上で、既存の Python VOICEVOX CORE ワーカー契約（`worker.py`: `--runtime-dir`, `--data-dir`, `--managed`, `--port 0`, `--expected-version` → `{"ready":true,"port":...}` → ループバック HTTP `/speakers`・`/audio_query`・`/synthesis`）を呼び出し、Rust 側で WAV を厳格検証して実 Windows `waveOut` デバイスへ再生・即時停止・子プロセス回収できるネイティブバイナリー `soda-desktop-voice` を提供する。Node.js 互換層や初回移行処理は追加しない。

## 対象範囲
- **クロスプラットフォーム Python 合成＋WAV 検証＋再生コア (`crates/desktop-assistant/src/windows_voice.rs`)**:
  - 入力検証（違反時は exit `2`）: `--python` / `--assets-dir` / `--runtime-dir` / `--data-dir` / 任意 `--python-path` は絶対パス必須、`--core-version` は 1..=64 文字（ASCII 英数字・`.`・`-`）、`--speaker` は `0..=i32::MAX`、`--text` は 1..=4096 UTF-8 バイト（`\n`/`\r`/`\t` 以外の制御文字・NUL 拒否）、`--device` は 0 始まり数値インデックス、`--output` は非空・NUL なし。
  - Python ワーカー管理: 子プロセスを固定 argv（シェル非経由）で起動し、stdout の 1 行目 JSON（`ready == true`, `port` 有効）を最大 30 秒で待機、ループバック HTTP（`127.0.0.1:<port>`）のみで通信し、正常完了・エラー・停止・タイムアウトの全経路で `stdin` クローズ＋`kill()`＋`wait()` による確実回収を行う。
  - WAV 検証: `RIFF`/`WAVE`/`fmt `/`data` チャンク、PCM 形式（`audio_format == 1`）、`channels` 1..=2、`sample_rate` 8000..=192000、`bits_per_sample == 16`、最大 32 MiB、`data` 非空かつブロック整列を検証し、不正 WAV は再生・保存せず exit `1` で拒否する。
  - Windows 実機再生（Win32 `winmm` `waveOut*` API + `WaveOutGuard` RAII）: 実 `waveOut` 出力デバイス列挙、PCM 再生、再生中の stdin `"stop\n"` 即時停止（`waveOutReset` → `waveOutUnprepareHeader` → `waveOutClose`）、停止後の同デバイス再再生、期限（130 秒）超過時の強制停止。
  - `synthesize --output <PATH>`: 既存保護・シンボリックリンク拒否の原子的 WAV 保存（開始前事前検査＋`OpenOptions::create_new(true)`、既存時は exit `1`）。
- **ネイティブ CLI バイナリー (`crates/desktop-assistant/src/voice_main.rs`, `soda-desktop-voice`、Linux / Windows 双方ビルド対応)**:
  - `--help`（exit `0`）、`devices`（1 行 JSON で出力デバイス一覧）、`speakers`、`synthesize`、`speak [--device INDEX]`。
  - 終了コード境界: `0` 正常完了／停止／`--help`、`2` 不正引数・範囲外入力、`1` ワーカー起動／通信失敗・不正 WAV・存在しないデバイス・既存出力ファイル・再生失敗・非対応 OS。

## 非対象範囲（明示）
- macOS（`T10.04.macos` は別範囲）。
- VOICEVOX CORE 本体（DLL・話者モデル・Open JTalk 辞書）の配布同梱（利用者導入資産を `--python` / `--runtime-dir` / `--data-dir` で指定する）。
- OS 標準 SAPI 読み上げ（`T10.03.os-speech` は完了済み別範囲）。

## 受け入れ基準（AC）
- [ ] AC1: `crates/desktop-assistant/src/windows_voice.rs` と `crates/desktop-assistant/src/voice_main.rs`（`soda-desktop-voice`）が Linux / Windows MSVC 双方でビルド・単体テストを通過し、引数検証・WAV パーサー／境界検査・既存非上書き保存・`WaveOutGuard` RAII・終了コード `0/1/2` を満たすこと。
- [ ] AC2: `scripts/smoke_windows_voice.py` が Windows 11 実機 `soda-desktop-voice.exe`（PE `MZ`・SHA-256 記録）と実 Windows Python（`C:\Python314\python.exe`）＋`worker.py` 契約ワーカーを用い、(1) `--help` exit `0`・不正引数 exit `2`、(2) `devices` で実 `waveOut` 出力デバイス 1 件以上取得、(3) `speakers` 取得＆Python 子プロセス残留 0、(4) `synthesize --output` の有効 WAV 保存と同一パス再実行の上書き拒否（exit `1`・元 SHA-256 不変）、(5) `speak --device 0` の実 `waveOut` 再生完了、(6) 長尺 WAV の `speak --device 0` 中に stdin `"stop\n"` で 5 秒以内に即時停止（`status == "stopped"`・残留 `python.exe` 0）し直後に同デバイスで再再生成功、(7) 不正 WAV および存在しない `--device 999` の exit `1` 拒否を確認すること。
- [ ] AC3: `docs/voice-core.md`・`docs/windows-release.md` を更新し、`docs/migration/progress.json` の `T10.04.windows`（`1/6`）のみを `accepted` に同期、`migration-progress.py --check --previous`・`aidev smoke`（17/17）・独立最終レビュー（`FINDINGS: 0`）・`aidev verify --strict` を通過すること。
