# 判断記録: 20261213-native-windows-screenshot（T10.03.windows-capture）

- **D1（独立バイナリー＋専用 feature）**: `soda-desktop-assistant` は Linux GTK 3（`native-ui`）に依存するため、Windows 11 画面取得は追加クレートを増やさずに `native-windows-capture = ["dep:png", "dep:windows-sys"]` と `soda-desktop-screenshot.exe` として切り出し、Linux 側の `native-ui` 依存・挙動を一切変更しない構成とした。
- **D2（自窓非混入とフォールバック）**: Win32 `SetWindowDisplayAffinity(hwnd, WDA_EXCLUDEFROMCAPTURE)`（`0x11`）を既定とし、API が失敗した場合のみ取得直前の `ShowWindow(SW_HIDE)` + 80ms 待機 + `ShowWindow(SW_SHOW)` にフォールバックする二段構成とした。
- **D3（負座標マルチモニター対応）**: Windows の仮想デスクトップでは副モニターが負の `left`/`top` を持ち得るため、Linux X11 の既存 `Area` を変更せず、新たに `VirtualRect` / `VirtualChoice` を `screenshot.rs` へ追加した。
- **D4（実機自動化と対話保存の両立）**: 通常の利用者操作では Win32 `GetSaveFileNameW` で保存先を選択し、実機スモーク自動化用に `--save-path <PATH>` オプションを用意した（いずれの経路でも `write_png_new` による `create_new(true)` で既存ファイル上書きを禁止）。
