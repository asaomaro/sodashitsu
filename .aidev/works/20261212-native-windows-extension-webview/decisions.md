# 判断記録: 20261212-native-windows-extension-webview（T7.14.windows）

- **D1（サンドボックス iframe の観測方式）**: 拡張アプリ表示面は `allow-same-origin` を持たない不透明オリジンの `iframe`（Chromium/WebView2 の OOPIF）として隔離されるため、CDP `Target.setAutoAttach({ autoAttach: true, waitForDebuggerOnStart: false, flatten: true })` で子ターゲットへ自動アタッチして観測する方式を採用した。
- **D2（実ポインター操作）**: 採用版 Vue の `engageGuard.ts` / `displayOps.ts` が `ev.isTrusted === true` を要求するため、合成 `btn.click()` ではなく CDP `Input.dispatchMouseEvent`（実座標への `mouseMoved` / `mousePressed` / `mouseReleased`）で `"増やす"` を押下した。製品側のガードは一切緩めていない。
- **D3（旧 run 操作拒否の確認）**: 無効化前の `operate` セッションで WebView2 が実際に送信した `POST /api/v1/displays/action` ペイロードを CDP ネットワーク観測で取得し、無効化後に新規 `operation_id` を採番して再送することで、冪等重複ではなく失効 run 拒否（HTTP 404）を検証した。
- **D4（標準スモークの WSLg 環境分離）**: WSLg 環境変数の `DISPLAY=:0` / `WAYLAND_DISPLAY=wayland-0` が一部既存 Playwright スクリプトの `requestAnimationFrame` を停止させるため、`env -u DISPLAY -u WAYLAND_DISPLAY ./scripts/aidev smoke` で既定スモーク 17 本を実行し、既存スクリプト自体は変更しない方針とした。
