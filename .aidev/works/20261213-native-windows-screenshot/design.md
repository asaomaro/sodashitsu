# 設計書: Windowsで画面取得する（T10.03.windows-capture）

## 1. クレート・Feature 設計
- **`crates/desktop-assistant/Cargo.toml`**:
  - `png = { version = "=0.18.1", optional = true }` を `[target.'cfg(any(target_os = "linux", target_os = "windows"))'.dependencies]` へ移動（Linux `native-ui` の依存は不変、`Cargo.lock` の追加クレートなし）。
  - `[target.'cfg(target_os = "windows")'.dependencies]` の `windows-sys` に `Win32_UI_Controls_Dialogs`・`Win32_UI_HiDpi` を追加。
  - feature `native-windows-capture = ["dep:png", "dep:windows-sys"]` と `[[bin]] name = "soda-desktop-screenshot" path = "src/screenshot_main.rs" required-features = ["native-windows-capture"]` を追加。

- **`crates/desktop-assistant/src/lib.rs`**:
  - `pub mod screenshot;` の `#[cfg(...)]` を `#[cfg(any(all(target_os = "linux", feature = "native-ui"), feature = "native-windows-capture"))]` へ広げ、Linux `native-ui` と Windows `native-windows-capture` の両方で `screenshot` モジュールおよび `--lib screenshot` 単体テストを利用可能にする。

## 2. 共有取得コア（`crates/desktop-assistant/src/screenshot.rs`）
- 既存 Linux X11 の `Area`・`Choice<K>::capture`・`encode_png` は完全維持。
- マルチモニター仮想画面（負の `left`/`top` を含む）向けに `VirtualRect { left, top, width, height }` と `VirtualChoice<K>`（`SELECTION_LIFETIME = 30s`・世代一致・`used` 1 回限定・`VirtualRect` が仮想デスクトップ境界内かつ `MAX_SIDE = 8192` / `MAX_PIXELS = 16_777_216` 以下であることを検証）を追加する。
- BGRA → RGBA 変換ヘルパー `bgra_to_rgba(bgra, width, height, stride)` と、既存ファイルを上書きしない原子的保存ヘルパー `write_png_new(path, png_bytes)`（`OpenOptions::new().write(true).create_new(true)`、失敗時は既存ファイルを一切変更せず `io::ErrorKind::AlreadyExists` 等を返す）を実装・単体テストする。

## 3. Windows ネイティブ画面取得バイナリー（`crates/desktop-assistant/src/screenshot_main.rs`）
- CLI 解析（OS 非依存モジュールとしてテスト可能）:
  - `--help` / `-h` → 使用法を stdout 出力し exit `0`。
  - `--save-path <PATH>`（任意、実機自動化用: `"PNGを保存…"` 実行時にモーダルダイアログを開かず指定パスへ `write_png_new` で保存する。未指定時は Win32 `GetSaveFileNameW` で利用者が保存先を選択する）。
  - 未知引数・値欠落 → stderr へエラー出力し exit `2`。
- Win32 実装（`#[cfg(target_os = "windows")] mod windows`）:
  - 起動時に `SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2)` を呼び、真の物理画素座標を取得。
  - メインウィンドウ `"画面取得"` を作成し、`SetWindowDisplayAffinity(hwnd, WDA_EXCLUDEFROMCAPTURE)` で自窓を画面取得対象から除外する。`SetWindowDisplayAffinity` が失敗（`0`）した場合は、取得直前に `ShowWindow(hwnd, SW_HIDE)` + 短時間待機（80ms）で自窓を隠してから GDI 取得し、取得直後に `ShowWindow(hwnd, SW_SHOW)` で復帰するフォールバックを行う。
  - 子コントロール:
    - モニター一覧 `LISTBOX`（`IDC_LIST = 101`）: `EnumDisplayMonitors` + `GetMonitorInfoW` で実モニター（デバイス名・主表示・物理幅×高さ）を列挙し選択可能にする。
    - `"一覧を更新"`（`IDC_REFRESH = 102`）: モニター一覧を再列挙し世代番号を更新（画面取得 0 回）。
    - `"取得"`（`IDC_CAPTURE = 103`）: 現在の選択に対する `VirtualChoice` を検証（30 秒期限・世代/幾何一致・1 回限定）し、仮想画面 DC から対象モニター矩形を `BitBlt` + `GetDIBits`（32-bit top-down BGRA）で 1 回だけ読み取り、`bgra_to_rgba` + `encode_png`（8 MiB 上限）してメモリ内プレビュー状態へ保持し、ウィンドウを再描画（`StretchDIBits` でプレビュー描画）する。
    - `"PNGを保存…"`（`IDC_SAVE = 104`）: 取得済み PNG が無ければ理由を表示。`--save-path` 指定時はそのパス、未指定時は `GetSaveFileNameW`（キャンセル時は書込み 0 回）で保存先を得て `write_png_new` を実行し、成功/既存保護/エラー理由をステータスラベルへ表示する。
    - `"閉じる"`（`IDC_CLOSE = 105`）および `WM_CLOSE`: メモリ上の未保存画像を破棄して `DestroyWindow` → `PostQuitMessage(0)` → exit `0`。
    - ステータス表示 `STATIC`（`IDC_STATUS = 106`）。
- 非 Windows ターゲットでは `screenshot_main.rs` が明確な非対応メッセージを出して exit `2` とする（`--help` は exit `0`）。

## 4. 実機検証（`scripts/smoke_windows_screenshot.py`）
- Windows MSVC リリースビルド済み `soda-desktop-screenshot.exe`（PE `MZ`、SHA-256 記録）を対象に以下を実機 Windows 11 上で検証:
  1. CLI 境界: `--help` exit `0`、不正引数 exit `2`。
  2. 未取得終了: 起動 → Win32 ウィンドウタイトル `"画面取得"` と実モニター一覧（`LB_GETCOUNT >= 1`）を確認 → `"一覧を更新"`（`WM_COMMAND IDC_REFRESH`）→ 未取得のまま `WM_CLOSE`（exit `0`）→ 出力ファイル未作成を確認。
  3. 取得・プレビュー・自窓非混入・保存: `--save-path <new.png>` で起動 → Win32 `GetWindowDisplayAffinity(hwnd)` が `WDA_EXCLUDEFROMCAPTURE`（`0x11`）であることを確認 → `"取得"`（`WM_COMMAND IDC_CAPTURE`）→ ステータスに取得完了（寸法・PNG サイズ）が表示されることを確認 → `"PNGを保存…"`（`WM_COMMAND IDC_SAVE`）→ `WM_CLOSE`（exit `0`）→ `<new.png>` が有効な PNG（`IHDR` 寸法が実モニター物理寸法と一致、サイズ `<= 8 MiB`、非空画素）であることを確認。
  4. 既存ファイル保護: 既知バイト列の既存ファイルへ `--save-path <existing.png>` で起動 → `"取得"` → `"PNGを保存…"` → ステータスに既存保護エラーが表示され、`WM_CLOSE`（exit `0`）後に既存ファイルのバイト列・SHA-256 が完全に不変であることを確認。

## 5. ドキュメント・台帳
- `docs/desktop-assistant.md` に Windows 11 画面取得（`soda-desktop-screenshot.exe`）のビルド・操作・上限・既存保護・実機スモーク手順を追記する。
- `docs/migration/progress.json` の `T10.03.windows-capture` のみを `accepted` に同期し、`docs/migration/progress.md`・親台帳を更新する。
