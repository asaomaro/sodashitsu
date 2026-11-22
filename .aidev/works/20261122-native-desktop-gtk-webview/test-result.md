# 検証 · Linuxの独立した操舵室WebView

固定候補 `f0e395ef` を外部の隔離worktreeでビルドした。隔離X11のXTestから実キーを送り、GTK/WebKitGTKと通常配布のVueをAT-SPIから観測した。生ログは `/tmp/soda-native-gtk-webview-fixed-f0e395ef.log`。

- AC1。実Vueのログインフォームへ入力してログインした。WebView内からキーボードで `pwd` を実行し、実PTYが返す作業フォルダを画面と独立した認証済みHTTPで確認した。
- AC2。二つの窓それぞれでGTKとWebKitの描画・ネットワーク子、所有管理WSが閉じることを観測した。同じ別クライアントの認証済みWSで終了前後に実PTYを操作し、開き直した窓でも通常どおり接続できた。
- AC3。同じオリジンの移動、独自IPCがないこと、別オリジン・リダイレクト・新規窓のリンクが発火しても外側のHTTPが到達しないこと、開き直した窓が初回ログインを要求することを確認した。
- 通知バイナリの単体と実GTKを回帰確認した。動的リンクの確認でもWebKitGTKをWebView用バイナリだけが読み込み、通知側はWebKitGTKを要求しないことを確認した。

## 配布バイナリの起動確認

```text
$ ./scripts/smoke --desktop-webview
$ vue-tsc --noEmit && vite build && node scripts/build-display.mjs
test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
ok GTK WebView runs ordinary Vue login and real PTY keys, then releases WebKit while the server and PTY continue
ok GTK WebView follows same-origin links and refuses cross-origin navigation, redirects, new windows and native IPC
$ ./scripts/smoke --desktop-notices
test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 1.38s
test result: ok. 13 passed; 0 failed; 0 ignored; 0 measured; 110 filtered out; finished in 0.04s
ok native GTK shows real PTY waiting, clears rows, isolates workspaces, and ignores decisions from the replaced run
ok native GTK waits for both feeds on initial and replacement sockets, clears on revocation, and closes only its socket
$ ldd "$CARGO_TARGET_DIR/release/soda-desktop-webview" | rg 'libwebkit2gtk-4.1' && ! ldd "$CARGO_TARGET_DIR/release/soda-desktop-assistant" | rg 'libwebkit2gtk-4.1'
	libwebkit2gtk-4.1.so.0 => /lib/x86_64-linux-gnu/libwebkit2gtk-4.1.so.0 (0x0000746c13200000)
$ /home/asaomaro/.cargo/bin/cargo fmt -- --check && git diff --check HEAD
smoke: pass (exit 0, 4 本)
```
