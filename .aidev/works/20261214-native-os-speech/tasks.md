# タスク計画: OS の音声で読み上げて停止する（T10.03.os-speech）

## タスク
- [x] T1: `os_speech` コア・`soda-desktop-speech` バイナリー・`soda-desktop-assistant os-speech` 導線の実装と Linux・Windows MSVC 単体テスト・ビルド
      AC: AC1
      対象: `crates/desktop-assistant/Cargo.toml`, `crates/desktop-assistant/src/lib.rs`, `crates/desktop-assistant/src/os_speech.rs`, `crates/desktop-assistant/src/speech_main.rs`, `crates/desktop-assistant/src/main.rs`
      検証: `rustfmt --edition 2024 --check`、Linux `CARGO_BUILD_JOBS=2 cargo test --release --locked -p sodashitsu-desktop-assistant --features native-ui --lib os_speech`・`--bin soda-desktop-speech`・`--features native-ui --bin soda-desktop-assistant` および両バイナリーの Linux リリースビルド、Windows MSVC `cargo.exe test --release --locked -p sodashitsu-desktop-assistant --lib os_speech`・`--bin soda-desktop-speech` およびリリースビルド（`soda-desktop-speech.exe`）を通す。
- [x] T2: Windows 11 実機 SAPI 読み上げ・停止・WAV 検証＆Linux 境界スモークの実装と実行
      AC: AC1, AC2
      対象: `scripts/smoke_os_speech.py`
      検証: `python3 -m py_compile scripts/smoke_os_speech.py && timeout -k 5 120 python3 scripts/smoke_os_speech.py` を実行し、Windows 11 実機 `soda-desktop-speech.exe`（PE `MZ`・SHA-256）での音声一覧・実デバイス読み上げ・途中 `"stop"` 停止・非無音 WAV 出力・既存保護・境界 exit 0/1/2 および Linux 境界を確認する。
- [ ] T3: ドキュメント更新・進捗台帳同期・標準スモーク・独立最終レビュー・マージ
      AC: AC3
      対象: `docs/desktop-assistant.md`, `docs/windows-release.md`, `docs/migration/progress.json`, `docs/migration/progress.md`, `.aidev/works/20261115-native-sodashitsu/tasks.md`, `.aidev/works/20261214-native-os-speech/{decisions,test-result,review}.md`
      検証: `docs/desktop-assistant.md`・`docs/windows-release.md` 追記、`T10.03.os-speech` のみ `accepted` 同期、`python3 scripts/migration-progress.py --check --previous <prev>`、`env -u DISPLAY -u WAYLAND_DISPLAY ./scripts/aidev smoke`（17/17）、独立最終レビュー（`FINDINGS: 0`）、`./scripts/aidev verify --strict` を通して `main` へマージ・push する。

## 変更箇所と検証の対応
| 変更箇所 | 壊れ得る利用操作 | 確認する試験 |
| --- | --- | --- |
| `crates/desktop-assistant/{Cargo.toml,src/lib.rs,src/os_speech.rs,src/speech_main.rs,src/main.rs}` | OS 音声合成の引数検証・Base64 エンコード・SAPI/Linux 呼出・停止・終了コード | Linux/Windows MSVC `cargo test --release --locked -p sodashitsu-desktop-assistant`・両 OS ビルド |
| `scripts/smoke_os_speech.py` | Windows 11 実機 SAPI 音声一覧・実デバイス再生・途中停止・非無音 WAV・既存保護・Linux 境界 | `python3 scripts/smoke_os_speech.py` |
| `docs/{desktop-assistant,windows-release}.md`・`docs/migration/progress.{json,md}`・親台帳 | OS 音声合成仕様・進捗台帳整合・標準スモーク | `migration-progress.py --check --previous`、`aidev smoke`、`aidev verify --strict` |
