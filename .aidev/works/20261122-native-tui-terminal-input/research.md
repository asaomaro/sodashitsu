# 調査 · Linux端末入力の参照実装

- F1。固定TypeScript版 `176b20258b2082fa92b70abebc07e08e3023caef` の `packages/tui/src/input/decode.ts` と `app/TuiApp.ts`。端末から届くUTF-8を逐次復号し、ペースト終了の印の途中を保持する。ESC単独は25ms、組立中のエスケープ列は150ms。応答の列とキーを分ける。ペーストはキールーターを通らない。
- F2。同版の `input/encode.ts` と `input/keys.ts`。外側の通常キーを基本に、修飾の無いカーソル操作を確定済み画面のDECCKMに合わせる。ペーストの改行は維持し、内側が求めるときに境界で包む。Ctrl+B q は終了、Ctrl+B Ctrl+B は一つの入力。
- F3。現行の `crates/server/src/runtime/ws.rs` と `crates/server/src/runtime/panes/{hub,owner}.rs`。通常管理WSの `pane_input` は完全なペインとrun、正規base64url、1〜8192バイトを検証する。サーバーが現在の所有と認証を確認してPTY書込みキューに投入し、受理したバイト数を返す。正常応答は端末アプリが読んだことの証明ではない。管理WSはサーバー側の3秒の処理期限で結果不明を返し得る。
- F4。現行の `web/src/client.ts` と `crates/terminal/src/render.rs`。Vueは描画済みの同じrunでだけ入力を受け付け、合計64KiB・最大32件・1応答待ち、5ms間隔。失効した世代は再送しない。投影がカーソル、キーパッド、ブラケットペーストなどの最新モードを供給する。
- F5。端末版の現行 `crates/tui/src/{tty,view,projection,connection}.rs`。外側TTYの保存と復元、実PTYの現行run選択、確定後に描画とACK、受信側の状態失効は既に共通化されている。閲覧用の通常入力とリサイズはペインへ流さない。入力用はその認証・投影を再利用できる。
