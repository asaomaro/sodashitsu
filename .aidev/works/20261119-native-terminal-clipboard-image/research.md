# 調査 — 画像の貼り付けと現行端末

- 元のSodashitsuの `docs/herdr-parity.md` のH44および `packages/web/src/term/ImagePaster.ts::send` は、PNG・JPEG・GIF・WebPの16MiBまでをサーバーの `clipboard-images` に保存し、その絶対パスをPTYに貼る。OSクリップボードへサーバーから書き込まない。ブラウザーの通常貼り付けと、画像を読めないときに元のキーへ戻る操作がある。
- Rust版の `web/src/components/TerminalPane.vue` のpaste handlerは、xtermが表示され、対象が入力を受けられ、端末にフォーカスがあるときに `text/plain` を送る。キーとIMEの分離、 `keyboard.ts::pasteInput` のブラケット貼り付け、 `client.ts::Client` の接続世代と入力先の改訂を再利用する。
- `crates/server/src/runtime/http.rs::pane_action` が `Soda-Connection-Id` と `Soda-Run-Id`、ログインCookieを検証する。 `runtime/panes/hub.rs::execute` で現在のrun、起動中のPTYと入力を確認する。起動・停止や以前のrunの体系を使えて、画像固有の認証を増やす必要はない。
- `crates/server/src/runtime/storage.rs::StateFiles::checked_parent` と `crates/persist/src/file.rs::ParentDir::create_child_private` で、現在の状態ディレクトリの所有資格と専用ディレクトリを束縛できる。原子的なファイル作成には `crates/persist/src/atomic.rs::PreparedWrite` の `CommitMode::CreateOnly` がある。既存の一般artifact作成には8MiBの上限があるため、その上限を変えず画像の16MiBと回収用のファイル確認を別の処理として確かめる。
- 画像を使う間だけ最大1件の全文を保持する案と、複数の小さいチャンクをディスクへ直接書く案を比較した。最初の通常HTTP実装は、確実に認証した後に1件16MiBまで受け付ける。有界な一件の実績を測り、SSH用の転送と直接書込みは中継制限を基に設計する。
