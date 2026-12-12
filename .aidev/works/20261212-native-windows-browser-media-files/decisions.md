# 意思決定記録: 20261212-native-windows-browser-media-files（T13.01.windows）

## D1: Windows ネイティブ `node.exe` + ローカル CDP による実機 Chrome / Edge 直接駆動
- **決定**: WSL2 側から `scripts/smoke_windows_browser_media_files.mjs` が隔離 `soda`・実 PTY・per-run 共有シークレット認証付き制御 HTTP API を起動し、Windows 11 ホスト上のネイティブ `node.exe`（`win32 x64 v24.19.0`）が `scripts/win_cdp_media_driver.mjs` を実行して `chrome.exe` と `msedge.exe` を Windows ローカル CDP（`127.0.0.1:<port>`）で直接駆動する。
- **理由**: WSL2 interop では fd 3/4 のパイプ転送（`--remote-debugging-pipe`）が閉鎖されるため、Windows 側 `node.exe` の標準 `fetch` + `WebSocket` で Windows ローカル CDP へ接続する方式が外部依存ゼロ・ファイアウォール不要で最も確実である。

## D2: 製品コード変更なしで固定 release バイナリー `target/release/soda` を検証
- **決定**: 製品コードを変更せず、固定 release バイナリー `target/release/soda`（SHA-256: `7deb3f2a9a47cd154c588b35d998f15cfd5becfde0d80289247b9c1b3a2c9536`）で Windows 11 Chrome・Edge 実機検証を完了した。

## D3: 残余段階の扱い
- **決定**: `T13.01.windows` のみ `accepted` とし、`T13.01.macos`（対象外: 実機なし）は `remaining` を維持する。Windows ブラウザーの IME・アクセシビリティ・CLI 画面連携は次 work `T13.04.windows` で扱う。
