# 事前調査 · LinuxのWayland画像クリップボード

## 固定TypeScript版と現行Rust

- 固定 `176b20258b2082fa92b70abebc07e08e3023caef` の `packages/tui/src/clipboard.ts::readClipboardImage` は、通常LinuxのWAYLAND_DISPLAYがあると `wl-paste --list-types` と `wl-paste --type MIME` を使う。X11と同じMIMEの優先順と画像読取りの期限を使う。SSHとWSLは別扱い。
- 現行Rustの `crates/tui/src/clipboard.rs::read_image/read_x11/capture` には単一の読取り期限、4KiB/16MiBの上限、取消・子プロセスの回収がある。 `Viewer::drive` と `ClipboardJob::start` は描画中も処理・回収し、選択または終了時は子を置き去りにしない。 `Endpoint::upload_clipboard` と `Interactive::clipboard_input` はクリップボードの種類に依存しない。
- `scripts/smoke_terminal_clipboard.py` は実X11の部分と、HTTP・内外のPTY・対象run・ログアウトを観測する共通部分を持つ。既存の画像試験を実Waylandでも同じ経路から実行できる。

## 実機と独立した環境での実現性

Ubuntuパッケージから `sway`、 `wl-clipboard` と必要な実行ライブラリを一時ディレクトリへ展開した。検証専用の0700権限のXDG_RUNTIME_DIRでSwayのheadlessバックエンドとpixmanを用いた。専用ソケットに `wl-copy --foreground --type image/png` で実バイトを書き、 `wl-paste --list-types` と `wl-paste --type image/png` で同じバイトを読んだ。ログは `/tmp/soda-native-clipboard-wayland-isolation.log`。利用中のコンポジターやクリップボードとの共有はない。
