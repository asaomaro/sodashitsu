# 意思決定記録: 20261212-native-wsl-media-and-files（T13.01.more-linux）

## D1: 製品コード変更なしで固定 release バイナリーを検証
- **決定**: 製品コードは変更せず、固定 release バイナリー `target/release/soda`（SHA-256: `7deb3f2a9a47cd154c588b35d998f15cfd5becfde0d80289247b9c1b3a2c9536`）および `target/release/soda-desktop-webview`（SHA-256: `f03ce1e35d7830279417d4cff0452405d425e6bce965bd723280bdbefb5286a8`）で実機 WSL2 + WSLg 検証を実施した。
- **理由**: ブラウザー（実 Chromium）・WSLg WebView・`sodashitsu-tui` 単体試験の全項目が製品コード変更なしで通過したため。

## D2: adopted Vue の実経路に合わせたファイルドロップ・クリップボード・OSC 1337 検証
- **決定**: ファイル受け渡しは adopted Vue の実端末経路（`.terminal-pane` `@drop` → `NativeFileInput.dropTransfer` → `POST /api/v1/panes/{id}/dropped-file`）、クリップボード画像貼り付けはフォーカス済み `.xterm-helper-textarea` の `ClipboardEvent('paste')`（`TerminalRegistry` → `NativeImageInput` → `POST /api/v1/panes/{id}/clipboard-image`）、OSC 1337 は実パーサー要件（`inline=1;size=<bytes>;width=4;height=2;preserveAspectRatio=0`）で検証した。
- **理由**: `DesktopFiles.vue` の `<input type="file">` はリモートデスクトップ共有転送の別機能であり、通常端末の実利用経路と一致させるため。

## D3: 残余段階の扱い
- **決定**: `T13.01.more-linux` のみ `accepted` とし、`T13.01.windows`・`T13.01.macos` は `remaining` を維持する。
