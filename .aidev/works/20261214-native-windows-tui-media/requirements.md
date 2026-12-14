# 要件定義: Windowsの端末版でメディア・質問・通知を使う（T9.03.windows）

## 目的
Windows 11（`x86_64-pc-windows-msvc`）上のネイティブ端末版 `soda-tui.exe` において、画像（`--inline-images`・クリップボード画像アップロード）、Windows クリップボード（実 Win32 クリップボードからの UTF-8 ペースト）、ファイル転送（`/api/v1/panes/<pane_id>/dropped-file`）、質問（一覧・回答／取消）、および通知（拡張通知一覧）の提供範囲を実装し、実機 Windows 11 で検証して `T9.03.windows` を受入する。

## 受け入れ基準（AC）
- [ ] AC1: クロスプラットフォーム接続 API と `soda-tui.exe` のメディア・クリップボード・ファイル・質問・通知コマンド実装（Linux・Windows MSVC 単体テスト＆ビルド） — `crates/tui/src/connection.rs` で `clipboard`（`ClipboardTarget`, `UploadError`, `upload_clipboard`）・`Endpoint::with_inline_images`・接続 ID 取得をクロスプラットフォーム化し、`crates/tui/src/bin/soda_tui.rs` に以下を実装すること（`crates/tui/src/lib.rs` の `#![forbid(unsafe_code)]` は維持）:
  - 接続時 `--inline-images` フラグ
  - `upload-image --url <URL> --pane <UUID> --file <PNG_PATH>`: 有界 PNG を `/api/v1/panes/<pane>/clipboard-image` へアップロードし保存パス JSON を出力
  - `upload-file --url <URL> --pane <UUID> --file <PATH>`: 有界ファイルを `/api/v1/panes/<pane>/dropped-file` へアップロードし保存パス JSON を出力
  - `clipboard-paste --url <URL> --pane <UUID>`: Windows 上で Win32 クリップボード（`CF_UNICODETEXT`）から UTF-8 テキストを読み取り、対象ペインへ送信
  - `questions --url <URL>` / `answer --url <URL> --question <UUID> --run <UUID> (--answers <JSON_OBJ> | --cancel)`: 認証済み WS（`question_subscribe_text`, `question_list`, `question_respond`）で質問の取得・回答・取消を実行
  - `notices --url <URL>`: `GET /api/v1/extension-notices` を取得して 1 行 JSON 出力
  - 不正引数・非ループバックは exit `2`、未認証／無効セッションは exit `3`
- [ ] AC2: Windows 11 実機スモーク（`scripts/smoke_windows_tui_media.py`） — Windows 11 実機の `soda-tui.exe`（PE `MZ`・SHA-256 記録）と隔離 `soda serve` に対して以下をすべて実機検証すること:
  1. 未認証境界（無効 43 文字 `SODA_SESSION` で `upload-image`, `upload-file`, `clipboard-paste`, `questions`, `notices` が exit `3`）。
  2. `--inline-images` 付き通常接続・描画・`Ctrl+B q` 離脱（exit `0`）。
  3. `upload-image`: Windows 上の PNG ファイルをアップロードし、サーバー側 `clipboard-images/` に実ファイルが保存されることを確認。
  4. `upload-file`: Windows 上の UTF-8 テキストファイルをアップロードし、サーバー側 `dropped-files/` に同一内容が保存されることを確認。
  5. `clipboard-paste`: PowerShell `Set-Clipboard` で Windows 11 実機クリップボードへ日本語 UTF-8 コマンドを設定し、`soda-tui.exe clipboard-paste` により実 PTY へ貼り付け・実行されることを確認。
  6. `questions` & `answer`: サーバー側で `sodactl ask` により質問を発行し、Windows 11 `soda-tui.exe questions` で質問を検出、`soda-tui.exe answer` で回答して `sodactl ask` が同一回答を受け取り正常終了することを確認。
  7. `notices`: 承認済み拡張が `notice.publish` で通知を発行し、Windows 11 `soda-tui.exe notices` で通知が取得できることを確認。
  8. 全検証後もサーバー PTY が同一 `run_id` のまま継続していることを確認。
- [ ] AC3: ドキュメント・進捗台帳・標準検証 — `docs/windows-release.md` へ `soda-tui.exe` のメディア・クリップボード・ファイル・質問・通知の提供範囲と非対象範囲（`T9.03.macos`・Kitty/Sixel ネイティブ端末グラフィックス描画等）を明記し、`docs/migration/progress.json` の `T9.03.windows`（重み `1/11`）のみを `accepted` に同期し、`migration-progress.py --check --previous`・`aidev smoke`（17/17）・独立最終レビュー（`FINDINGS: 0`）・`aidev verify --strict` を通すこと。

## 非対象
- `T9.03.macos`（macOS）、`T9.03.extra-linux`（Linux 追加端末／Wayland）、Windows コンソール上での Kitty/Sixel ピクセル直接描画、旧 Node.js 互換・初回移行処理。
