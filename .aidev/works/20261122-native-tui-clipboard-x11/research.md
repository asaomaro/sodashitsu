# 事前調査 · Linux端末版のX11画像クリップボード

## 固定TypeScript版の動作

`176b20258b2082fa92b70abebc07e08e3023caef` の `packages/tui/src/clipboard.ts::isRemoteSession/readClipboardImage` はSSH越しの読取りを止め、Linux X11で `xclip -selection clipboard -target TARGETS -out` と選んだMIMEの取得を順に使う。画像の優先順はPNG、JPEG、GIF、WebP。 `packages/tui/src/image/ImagePaster.ts::fromKey/upload` はCtrl+Vで画像を先に読み、2秒で読取りを打ち切って通常のCtrl+Vを返す。成功時は返った画像パスを端末へ貼り、その後に保留中のキーを流す。ブラケットペーストは貼る時点のモードを参照する。

## 現行Rustの結線

- `crates/tui/src/connection.rs::Endpoint::open` は管理WSのwelcomeと接続IDを検証し、Writerはペインとrunを固定する。この接続IDを使って画像のHTTP要求と同じ端末を結び付けられる。
- `crates/server/src/runtime/http/clipboard_image.rs::receive` は通常のセッションcookie、`Soda-Connection-Id`、`Soda-Run-Id`、画像のContent-Typeを照合する。画像を `POST /api/v1/panes/{pane}/clipboard-image` で送る。成功は201と `{"path":"絶対パス"}`。上限とMIME・パスは `crates/protocol/src/clipboard_image.rs` にある。 `web/src/client.ts::prepareImage` と `web/src/clipboard-image.ts::clipboardImagePath` が現在使っている。
- `crates/tui/src/input.rs::route_key` はブラケットペースト内のキーと外の制御キーを区別する。 `Interactive::route/take/begin_switch` は上限付きFIFOと切替時の破棄を実装しており、ViewerのWSは描画後ACK済みのrunへだけ入力する。画像読取り・HTTP待ちにもこの同じ境界が必要。
- CLIは `SODA_SESSION` を起動環境から読む。X11補助プロセスへはクリップボード接続に必要な変数だけを渡す。

## 実行環境で確認したこと

既存のX11ソケットディレクトリは読み取り専用。Ubuntuの `xvfb` パッケージを一時ディレクトリに展開し、ユーザー・マウント・ネットワーク名前空間の中で専用のX11ソケットとXauthorityを用意した。ホストの選択領域とは独立したXvfbに本物の `xclip` で画像MIMEを登録し、別プロセスでTARGETSと実バイトを読んだ。検証ログは `/tmp/soda-native-clipboard-x11-isolation-r2.log`。補助プロセスにシェルを介さず、選択されたバイトを一定の上限まで読める。

## 実装時の注意

HTTPの送信と接続の駆動は同じジョブが所有する。画像読取りや送信キャンセルが起きた際、ブラウザーと同じように送信元の接続を破棄できる。サーバーで既に保存済みの画像は既存の保存・回収契約に従う。遅れた応答のパスは別runへ送らない。
