# 判断記録: Windowsの通常・専用WebView（T10.02.windows）

1. **`wry::WebViewBuilder::build(&window)` の採用（`unsafe` 面最小化）**:
   - `wry` 0.57.2 の Windows 実装は `build(&window)` で内部的に `resize_to_parent()` と `SetWindowSubclass` による `WM_SIZE` 自動追従を行うため、`GWLP_USERDATA` 生ポインタや自前 `WM_SIZE` ハンドラを持たず、`ComGuard`（`S_OK`/`S_FALSE` のみ `CoUninitialize`）と `WindowGuard`（未破棄時のみ `DestroyWindow`）の RAII で安全な解放順（`WebView` → `WebContext` → `WindowGuard` → `ComGuard`）を保証した。
2. **本番バイナリのセキュリティ境界維持**:
   - Linux 版と完全に同一の契約（`with_incognito(true)`・`with_devtools(false)`・`NewWindowResponse::Deny`・`PermissionResponse::Deny`・`permits_navigation`）を Windows 版にも適用し、実機スモーク側の観測はプロセス外の `WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS` と Win32 ウィンドウ API に限定した。
3. **`Cargo.lock` の最小更新**:
   - `raw-window-handle = "=0.6.2"` と `windows-sys = "=0.61.2"` はいずれも `Cargo.lock` 既存バージョンであり、新規クレート追加やバージョン変更を行わず `sodashitsu-desktop-assistant` の依存エッジ 2 行のみを更新した。
