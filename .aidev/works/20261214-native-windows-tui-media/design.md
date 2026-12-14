# 設計書: Windowsの端末版でメディア・質問・通知を使う（T9.03.windows）

## 1. `crates/tui` のクロスプラットフォーム化
- **`crates/tui/Cargo.toml`**:
  - `[target.'cfg(target_os = "windows")'.dependencies]` の `windows-sys = "=0.61.2"` features へ `"Win32_System_DataExchange"`, `"Win32_System_Memory"` を追加（`CF_UNICODETEXT` は `soda_tui.rs` 側で `const CF_UNICODETEXT: u32 = 13;` として定義、既存 `Cargo.lock` の同版を再利用し追加ダウンロードなし）。
- **`crates/tui/src/connection.rs`・`crates/tui/src/connection/clipboard.rs`**:
  - `mod clipboard; pub use clipboard::{ClipboardTarget, UploadError};` の `#[cfg(target_os = "linux")]` を外し、`Connection.clipboard: ClipboardTarget` および `ClipboardTarget::connection_id(&self) -> Uuid` をクロスプラットフォーム化する。
  - `Endpoint::with_inline_images(mut self, enabled: bool) -> Self` の可視性を `pub(crate)` から `pub` へ広げる。
  - サーバー（Linux/WSL2 上の `soda serve`）が返す POSIX 絶対パス（`/tmp/.../clipboard-images/...` 等）は Windows 上の `Path::is_absolute()` で `false` になるため、`clipboard::image_path` および新規 `Endpoint::upload_dropped_file` のパス検証では `path.starts_with('/')` かつ `..`・制御文字・NUL を禁止する POSIX セグメント検証を用いる。
  - `Endpoint::upload_dropped_file(&self, session: &str, scope: ClipboardTarget, file_name: &str, bytes: Vec<u8>) -> Result<String, UploadError>` を追加（`POST /api/v1/panes/{pane}/dropped-file` へ `soda-connection-id`, `soda-run-id`, `soda-file-name` (`URL_SAFE_NO_PAD` base64), `soda-file-length`, `content-type: application/octet-stream` で送信し、返却 JSON の保存パスを POSIX セグメント検証して返す）。
  - `crates/tui/src/lib.rs` の `#![forbid(unsafe_code)]` は維持する。

## 2. `soda-tui` サブコマンドと Win32 クリップボード（`crates/tui/src/bin/soda_tui.rs`）
- **CLI 解析（単体テスト対象）**:
  - 既存の既定アタッチモード（`--url`, `--pane`, 任意 `--cols`, `--rows`, 新規 `--inline-images`）を完全維持。
  - サブコマンド:
    - `upload-image --url <URL> --pane <UUID> --file <PATH>`: PNG ファイルを最大 16 MiB で読み込み、`endpoint.connect(pane, &session)` → `endpoint.upload_clipboard(&session, conn.clipboard, "image/png", bytes)` → `{"path":"..."}` 出力。
    - `upload-file --url <URL> --pane <UUID> --file <PATH>`: ファイルを最大 16 MiB で読み込み、`endpoint.connect(pane, &session)` → `endpoint.upload_dropped_file(&session, conn.clipboard, file_name, bytes)` → `{"path":"..."}` 出力。
    - `clipboard-paste --url <URL> --pane <UUID>`: Windows 上で `OpenClipboard(null)` → `GetClipboardData(CF_UNICODETEXT)`（`const CF_UNICODETEXT: u32 = 13;`）→ `GlobalLock` で UTF-16LE ヌル終端文字列を読み取り `GlobalUnlock` / `CloseClipboard`（RAII ガードで確実にクローズ）して UTF-8 化（非 Windows では未対応エラー exit `1`）。対象ペインへ接続し、`Projection::receive` が初回確定 `Snapshot` を返した後の `writer.ack(seq)` 完了を待ってから、4 KiB チャンク分割で `writer.input(chunk)` 送信＋`IncomingFrame::Reply` 照合を繰り返し、`{"pasted_bytes":N}` を出力。
    - `questions --url <URL>`: `Loopback::parse(&url)` → `endpoint.open(&session)`（WS）→ `welcome` 受信 → `{"id":1,"method":"question_subscribe_text"}` → `{"id":2,"method":"question_list"}` → 1 行 JSON 出力。
    - `answer --url <URL> --question <UUID> --run <UUID> (--answers <JSON_OBJ> | --cancel)`: 同様に WS 接続・`question_subscribe_text` → `question_respond`（回答時は `{"id":"<uuid>","run_id":"<uuid>","action":"answer","answers":<obj>}`、取消時は `{"id":"<uuid>","run_id":"<uuid>","action":"cancel"}` で `answers` を含めない）→ 1 行 JSON 出力。
    - `notices --url <URL>`: `Loopback::parse(&url)` → `endpoint.api_get(&session, "/api/v1/extension-notices")` → 1 行 JSON 出力。
  - 不正引数・非ループバック・不正 UUID・未設定 `SODA_SESSION` は exit `2`、認証拒否は exit `3`、その他実行失敗は exit `1`。

## 3. Windows 11 実機スモーク（`scripts/smoke_windows_tui_media.py`）
- 隔離 `soda serve`（`umask 077`, `0700`, `SODA_*` 除去）＋実 bash PTY＋承認済み Rust 拡張（`examples/app --enable-notices`）を用意し、Windows 11 実機で `soda-tui.exe`（PE `MZ`・SHA-256 記録）を実行:
  1. 未認証境界（無効 43 文字 `SODA_SESSION` で `upload-image` / `upload-file` / `clipboard-paste` / `questions` / `notices` がすべて exit `3`）。
  2. `--inline-images` 付きアタッチ → 描画確認 → `Ctrl+B q` exit `0`。
  3. Windows 一時ディレクトリーへ最小 PNG と UTF-8 テキストファイルを作成し、`upload-image` → サーバー側 `clipboard-images/` 実ファイル存在確認、`upload-file` → サーバー側 `dropped-files/` 実ファイル内容一致確認。
  4. PowerShell `Set-Clipboard -Value "printf 'WIN_CLIP_日本語OK\n' > <out_file>\n"` で Windows 11 実機クリップボードを設定 → `soda-tui.exe clipboard-paste` → 実 PTY の `<out_file>` に `WIN_CLIP_日本語OK` 出力を確認。
  5. `sodactl ask`（単一選択質問）をバックグラウンド起動 → `soda-tui.exe questions` で質問 ID と `run_id` を取得 → `soda-tui.exe answer --question <id> --run <run> --answers '{"q1":"opt_a"}'` → `sodactl ask` が `opt_a` を受け取り exit `0` で完了することを確認。
  6. 拡張 `notify` 操作で通知を発行 → `soda-tui.exe notices` で発行した通知 ID・タイトルが取得できることを確認。
  7. 全検証終了後、対象 PTY が同一 `run_id` で継続していることを確認。

## 4. ドキュメント・台帳
- `docs/windows-release.md` へ `soda-tui.exe` のメディア・クリップボード・ファイル・質問・通知の提供範囲と非対象範囲（`T9.03.macos`・ネイティブ端末ピクセル描画等）を追記。
- `docs/migration/progress.json` の `T9.03.windows`（重み `1/11`）のみを `accepted` に同期し、`docs/migration/progress.md`・親台帳を更新。
