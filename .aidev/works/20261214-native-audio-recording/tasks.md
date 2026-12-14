# タスク計画: ネイティブ窓で録音して確認・保存または停止する（T10.03.audio-recording）

## タスク
- [x] T1: `audio_recording` コア・Linux GTK3 録音窓（`soda-desktop-assistant record`）・`soda-desktop-recorder` バイナリーの実装と Linux・Windows MSVC 単体テスト・ビルド
      AC: AC1
      対象: `crates/desktop-assistant/Cargo.toml`, `crates/desktop-assistant/src/lib.rs`, `crates/desktop-assistant/src/audio_recording.rs`, `crates/desktop-assistant/src/recorder_main.rs`, `crates/desktop-assistant/src/linux/recording_window.rs`, `crates/desktop-assistant/src/main.rs`
      検証: `rustfmt --edition 2024 --check`、Linux `CARGO_BUILD_JOBS=2 cargo test --release --locked -p sodashitsu-desktop-assistant --features native-ui --lib audio_recording`・`--bin soda-desktop-recorder`・`--features native-ui --bin soda-desktop-assistant` および両バイナリーの Linux リリースビルド、Windows MSVC `cargo.exe test --release --locked -p sodashitsu-desktop-assistant --lib audio_recording`・`--bin soda-desktop-recorder` およびリリースビルド（`soda-desktop-recorder.exe`）を通す。
- [ ] T2: Windows 11 実機 `waveIn` 録音・停止・取消・非上書き保存＆Linux X11 実 GTK3/AT-SPI 録音窓スモークの実装と実行
      AC: AC1, AC2
      対象: `scripts/smoke_audio_recording.py`
      検証: `python3 -m py_compile scripts/smoke_audio_recording.py && env DISPLAY=:98 dbus-run-session -- timeout -k 5 120 /usr/bin/python3 scripts/smoke_audio_recording.py` を実行し、Windows 11 実機 `soda-desktop-recorder.exe`（PE `MZ`・SHA-256）での実 `waveIn` デバイス列挙・録音／停止／WAV 保存・既存保護・取消、および Linux X11 実 GTK3/AT-SPI 窓での操作・既存保護・終了を確認する。
- [ ] T3: ドキュメント更新・進捗台帳同期・標準スモーク・独立最終レビュー・マージ
      AC: AC3
      対象: `docs/desktop-assistant.md`, `docs/windows-release.md`, `docs/migration/progress.json`, `docs/migration/progress.md`, `.aidev/works/20261115-native-sodashitsu/tasks.md`, `.aidev/works/20261214-native-audio-recording/{decisions,test-result,review}.md`
      検証: `docs/desktop-assistant.md`・`docs/windows-release.md` 追記、`T10.03.audio-recording` のみ `accepted` 同期、`python3 scripts/migration-progress.py --check --previous <prev>`、`env -u DISPLAY -u WAYLAND_DISPLAY ./scripts/aidev smoke`（17/17）、独立最終レビュー（`FINDINGS: 0`）、`./scripts/aidev verify --strict` を通して `main` へマージ・push する。

## 変更箇所と検証の対応
| 変更箇所 | 壊れ得る利用操作 | 確認する試験 |
| --- | --- | --- |
| `crates/desktop-assistant/{Cargo.toml,src/{lib,audio_recording,recorder_main,main}.rs,src/linux/recording_window.rs}` | WAV エンコード・既存非上書き保存・Win32 `waveIn` RAII・GTK 録音窓状態遷移・終了コード | Linux/Windows MSVC `cargo test --release --locked -p sodashitsu-desktop-assistant`・両 OS ビルド |
| `scripts/smoke_audio_recording.py` | Windows 11 実機 `waveIn` 録音・停止・取消・非上書き保存、Linux GTK3/AT-SPI 録音窓操作・終了 | `env DISPLAY=:98 dbus-run-session -- /usr/bin/python3 scripts/smoke_audio_recording.py` |
| `docs/{desktop-assistant,windows-release}.md`・`docs/migration/progress.{json,md}`・親台帳 | 録音仕様・進捗台帳整合・標準スモーク | `migration-progress.py --check --previous`、`aidev smoke`、`aidev verify --strict` |
