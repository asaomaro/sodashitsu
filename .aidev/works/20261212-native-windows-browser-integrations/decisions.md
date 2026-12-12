# 意思決定記録: 20261212-native-windows-browser-integrations（T13.04.windows）

## D1: 信頼済み CDP IME API（`Input.imeSetComposition` + `Input.insertText`）の採用
- **決定**: Windows Chrome・Edge の IME 確定入力検証では、非信頼の合成 `CompositionEvent` ではなく、Chrome DevTools Protocol の `Input.imeSetComposition` + `Input.insertText` を用いてブラウザー側の信頼済み DOM Composition イベント経路を検証した。
- **理由**: 実ブラウザーの入力パイプライン（xterm.js の `CompositionHelper`）を通じた正確な UTF-8 確定入力を再現でき、かつブラウザー WebSocket の `terminal_commit` / `pane_output` 受信を確認してから実行することでタイミング競合を排除できるため。

## D2: 製品コード変更なしで固定 release バイナリー `target/release/soda`・`target/release/sodactl` を検証
- **決定**: 製品コードを変更せず、固定 release バイナリー `target/release/soda`（SHA-256: `7deb3f2a9a47cd154c588b35d998f15cfd5becfde0d80289247b9c1b3a2c9536`）および `target/release/sodactl`（SHA-256: `26c8b12567d06b0700578feb0f4bc7231354ddb7878a60aab79283685b427d03`）で Windows 11 Chrome・Edge 実機検証を完了した。

## D3: 残余段階の扱い
- **決定**: `T13.04.windows` のみ `accepted` とし、`T13.04.macos`（対象外: 実機なし）は `remaining` を維持する。
