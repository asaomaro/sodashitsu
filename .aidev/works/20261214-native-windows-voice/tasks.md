# タスク計画: Windows で Python 合成から再生・停止する（T10.04.windows）

## タスク
- [x] T1: `windows_voice` コアおよび `soda-desktop-voice` バイナリーの実装と Linux・Windows MSVC 単体テスト・ビルド
      AC: AC1
      対象: `crates/desktop-assistant/Cargo.toml`, `crates/desktop-assistant/src/lib.rs`, `crates/desktop-assistant/src/windows_voice.rs`, `crates/desktop-assistant/src/voice_main.rs`
      検証: `rustfmt --edition 2024 --check`、Linux `CARGO_BUILD_JOBS=2 cargo test --release --locked -p sodashitsu-desktop-assistant --lib windows_voice`・`--bin soda-desktop-voice` および Linux リリースビルド、Windows MSVC `cargo.exe test --release --locked -p sodashitsu-desktop-assistant --lib windows_voice`・`--bin soda-desktop-voice` およびリリースビルド（`soda-desktop-voice.exe`）を通す。
- [x] T2: Windows 11 実機 Python 合成＋`waveOut` 再生・停止・再再生スモークの実装と実行
      AC: AC1, AC2
      対象: `scripts/smoke_windows_voice.py`
      検証: `python3 -m py_compile scripts/smoke_windows_voice.py && timeout -k 5 120 python3 scripts/smoke_windows_voice.py` を実行し、Windows 11 実機 `soda-desktop-voice.exe`（PE `MZ`・SHA-256）と実 `C:\Python314\python.exe` でのデバイス列挙・`speakers`・`synthesize` 非上書き保護・`speak` 完了・`"stop\n"` 即時停止＆同デバイス再再生・残留 `python.exe` 0 件・不正 WAV／不明デバイス拒否を確認する。
- [x] T3: ドキュメント更新・進捗台帳同期・標準スモーク・独立最終レビュー・マージ
      AC: AC3
      対象: `docs/voice-core.md`, `docs/windows-release.md`, `docs/migration/progress.json`, `docs/migration/progress.md`, `.aidev/works/20261115-native-sodashitsu/tasks.md`, `.aidev/works/20261214-native-windows-voice/{decisions,test-result,review}.md`
      検証: `docs/voice-core.md`・`docs/windows-release.md` 追記、`T10.04.windows` のみ `accepted` 同期、`python3 scripts/migration-progress.py --check --previous <prev>`、`env -u DISPLAY -u WAYLAND_DISPLAY ./scripts/aidev smoke`（17/17）、独立最終レビュー（`FINDINGS: 0`）、`./scripts/aidev verify --strict` を通して `main` へマージ・push する。

## 変更箇所と検証の対応
| 変更箇所 | 壊れ得る利用操作 | 確認する試験 |
| --- | --- | --- |
| `crates/desktop-assistant/{Cargo.toml,src/{lib,windows_voice,voice_main}.rs}` | 引数検証・WAV 厳格パース・Python ワーカー起動回収・Win32 `waveOut` RAII 再生／停止・終了コード | Linux/Windows MSVC `cargo test --release --locked -p sodashitsu-desktop-assistant`・両 OS ビルド |
| `scripts/smoke_windows_voice.py` | Windows 11 実機 Python 合成→`waveOut` 再生・途中停止・再再生・既存保護・不正入力拒否 | `python3 scripts/smoke_windows_voice.py` |
| `docs/{voice-core,windows-release}.md`・`docs/migration/progress.{json,md}`・親台帳 | Windows 音声合成仕様・進捗台帳整合・標準スモーク | `migration-progress.py --check --previous`、`aidev smoke`、`aidev verify --strict` |
