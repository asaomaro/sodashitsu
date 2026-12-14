# 検証結果: Windowsの端末版でメディア・質問・通知を使う（T9.03.windows）

## 1. フォーマット・単体テスト・ビルド（T1）
- **HEAD**: `e503164a`
- **フォーマット**: `rustfmt --edition 2024 --check crates/tui/src/connection.rs crates/tui/src/connection/clipboard.rs crates/tui/src/bin/soda_tui.rs` → exit `0`
- **Linux 単体テスト**:
  - `CARGO_BUILD_JOBS=2 cargo test --release --locked -p sodashitsu-tui --lib clipboard` → exit `0`
  - `CARGO_BUILD_JOBS=2 cargo test --release --locked -p sodashitsu-tui --bin soda-tui` → exit `0`（2 passed）
- **Windows MSVC 単体テスト＆リリースビルド** (`x86_64-pc-windows-msvc`, `--target-dir %TEMP%\soda-win-target`):
  - `cargo.exe test --release --locked -p sodashitsu-tui`（`--lib`＋`--bin soda-tui` 双方）→ exit `0`
  - `cargo.exe build --release --locked -p sodashitsu-tui --bin soda-tui` → exit `0`
  - 生成物: `%TEMP%\soda-win-target\release\soda-tui.exe`（PE `MZ` 確認済み, SHA-256 `186a7febd1a7f06f476ae707892077648f349087659f1f0b36831daf41dcf207`）

## 2. Windows 11 実機 TUI メディア・クリップボード・ファイル・質問・通知スモーク（T2）
- **HEAD**: `707e0a27`
- **コマンド**: `python3 -m py_compile scripts/smoke_windows_tui_media.py && timeout -k 5 180 python3 scripts/smoke_windows_tui_media.py`
- **結果**: exit `0`
- **検証内容**:
  - `unauth_cases_exit3`: 5（`upload-image`, `upload-file`, `clipboard-paste`, `questions`, `notices` が無効 43 文字 `SODA_SESSION` で exit `3`）
  - `inline_images_detach_rc`: `0`（`--inline-images` アタッチ描画後に `Ctrl+B q` で正常離脱）
  - `uploaded_image`: `soda-image-b5711173-a964-42e5-a7d1-cbbcc113f25e.png`（サーバー `clipboard-images/` に PNG バイト一致で保存）
  - `uploaded_file`: `note.txt`（サーバー `dropped-files/` に UTF-8 バイト一致で保存）
  - `clipboard_pasted_bytes`: `80`（実 Windows 11 クリップボード経由で日本語コマンドを実行し `WIN_CLIP_日本語OK` 出力を確認）
  - `question_id`: `c2f73dee-6332-412f-9be6-38590dc0f4d7`, `question_answer`: `"opt_a"`（実 `sodactl ask` が exit `0` で回答受領）
  - `notice_id`: `d09a1ae4-4652-4d62-8093-80704dd0d116`（承認済み Rust 拡張 `examples/app --enable-notices` 発行通知を取得）
  - `run_id_preserved`: `b51bf9d3-0152-480b-a949-79b8cdbdee15`（全検証後に PTY が同一 `run_id` で継続）

## 3. 進捗台帳・標準スモーク（T3）
- `python3 scripts/migration-progress.py --check --previous <bdbfc9b7>`: exit `0`（`受入重み 60.70/67 (90.6%)`、完全受入 `47/67 (70.1%)`、受入済み `182/225`、`T9.03.windows` のみ増分）
- `env -u DISPLAY -u WAYLAND_DISPLAY ./scripts/aidev smoke`: exit `0`（17/17 PASS, 4m20s）
