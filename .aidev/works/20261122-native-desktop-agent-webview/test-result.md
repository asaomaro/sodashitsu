# 検証 · Linuxのエージェント専用WebView

固定候補 `3049744d` の配布版を別の作業ツリーでビルドした。隔離したX11とセッションバス上で、WebKitGTKの描画・入力・ナビゲーション・ウィンドウ終了を観測した。管理HTTP・WebSocket、PTYの受信ファイル、WebViewと補助プロセスの終了を独立に照合した。

- AC1。ログイン前には管理WSや購読が無かった。認証後は指定したワークスペースBのrunだけを購読し、実WebKitにB固有の出力が描画された。通常キーと実X11のPNGをBへ渡し、保存画像のバイト、保存パス、B以外のPTYの入力が空であることを確認した。通常窓は別に起動し、通常のワークスペース画面を確認した。
- AC2。誤ったワークスペースと古いrunでは、ウィンドウの表示にエラーが出て、管理購読・端末・入力が無かった。管理WSの張り直しとサーバでのセッション失効に読み取りを重ねたが、古い画像は保存・入力されなかった。再認証した同じrunは新しいキーを受け付けた。終了後のウィンドウは入力を拒み、新しいrunを購読しなかった。
- AC3。GTKを閉じると、所有する管理WS、ブラウザーの描画・ネットワーク子と、保留したX11の読み取りヘルパーが終了した。別の認証済み管理WSは同じ実PTYを引き続き操作できた。通常のWebView、画像貼り付け、独立GTK通知の回帰も確認した。

## 失敗の証跡

隔離パイロットでAT-SPIのアクセシブル名に本文が含まれず、エラー文の観測が失敗した。同じ実WebKitのテキストインターフェースで本文を確認するよう修正した。

```text
$ SODA_TEST_XVFB=/tmp/soda-xvfb.HSgn9VRA/root/usr/bin/Xvfb PYTHONDONTWRITEBYTECODE=1 /usr/bin/python3 scripts/smoke_desktop_agent_webview.py target/debug/soda target/debug/soda-desktop-webview
AssertionError: expected ('指定された端末はこのワークスペースにありません。',) and absence of ('端末への入力', '端末の出力と入力', '＋ 新規作成', '右に分割', 'ファイル', '接続先 · このPC', 'ログアウト'); observed ['エージェント端末 WebView', '', 'Sodashitsu — 操舵室', '画像を貼り付け', '閉じる']
```

## 外部作業ツリーでの起動確認

```text
$ ./scripts/smoke --desktop-agent-webview
 Test Files  2 passed (2)
      Tests  113 passed (113)
$ vue-tsc --noEmit && vite build && node scripts/build-display.mjs
test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
ok the dedicated window painted and sent keys and an image only to the requested real run, then released WebKit and WS
ok authenticated wrong-workspace and stale-run windows neither subscribed nor sent keys
ok the dedicated window recovered the same run after a socket cut and real session revocation without replaying old clipboard data
ok an open dedicated window stayed invalid after its run stopped and a new run replaced it
ok normal WebView launch still opened the ordinary workspace UI
$ PYTHONDONTWRITEBYTECODE=1 /usr/bin/python3 scripts/smoke_desktop_webview.py "$CARGO_TARGET_DIR/release/soda" "$CARGO_TARGET_DIR/release/soda-desktop-webview"
ok GTK WebView runs ordinary Vue login and real PTY keys, then releases WebKit while the server and PTY continue
ok GTK WebView follows same-origin links and refuses cross-origin navigation, redirects, new windows and native IPC
$ PYTHONDONTWRITEBYTECODE=1 /usr/bin/python3 scripts/smoke_desktop_webview_clipboard.py "$CARGO_TARGET_DIR/release/soda" "$CARGO_TARGET_DIR/release/soda-desktop-webview"
ok WebKit saved all four X11 image formats and the exact 16 MiB limit byte-for-byte, with paths and normal keys in the same real PTY
ok no native read without terminal focus and no file, path or fallback key for text-only, invalid or oversized data
ok real Vue received no stale result bytes on pane selection, a freshly painted run, socket replacement or logout
ok delayed bytes cannot enter a replacement document, and closing GTK cancels and reaps a blocked X11 helper
$ ./scripts/smoke --desktop-notices
test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 1.40s
test result: ok. 13 passed; 0 failed; 0 ignored; 0 measured; 110 filtered out; finished in 0.04s
ok native GTK shows real PTY waiting, clears rows, isolates workspaces, and ignores decisions from the replaced run
ok native GTK waits for both feeds on initial and replacement sockets, clears on revocation, and closes only its socket
$ /home/asaomaro/.cargo/bin/cargo fmt -- --check && git diff --check HEAD
smoke: pass (exit 0, 5 本)
```

固定候補では失敗なし。Vitest 113件、Rust単体19件、実環境13シナリオの計145件。LinuxのローカルX11を対象とし、通知ボタンからの起動、Waylandの画像、他OSへの配布は個別に記録する。この入口のスモークはWebKitGTKとX11の開発環境を持つ別作業ツリーで `--desktop-agent-webview` を明示して実行した。

## 再レビューの修正と対照試験

修正前 `3049744d` へ強化したスモークを当てた。HTTP状態を保留中に実runを入れ替えると、画面に接続済みと汎用エラーが残った。また、実WebKitが同じオリジンの別文書を要求した。

```text
$ SODA_TEST_XVFB=/tmp/soda-xvfb.HSgn9VRA/root/usr/bin/Xvfb PYTHONDONTWRITEBYTECODE=1 /usr/bin/python3 scripts/smoke_desktop_agent_webview.py /tmp/soda-native-agent-view-negative.TvhnGvyA/soda /tmp/soda-native-agent-view-negative.TvhnGvyA/soda-desktop-webview
AssertionError: ('指定された端末の実行は終了したか、別の実行に切り替わりました。', ['/tmp/soda-native-agent-webview-8klb6xq0/second-inner', 'ペイン 534f117d · 実行 5df45340', '接続済み', '操作を完了できませんでした（run_changed）。'])
$ unshare --user --map-root-user --mount --propagation private --net dbus-run-session -- /usr/bin/python3 /tmp/soda-native-agent-view-negative.TvhnGvyA/navigation.py /tmp/soda-native-agent-view-negative.TvhnGvyA/soda-desktop-webview
AssertionError: ('dedicated browser requested an unowned document', ['/?replaced'])
```

修正候補 `04753a1b` の配布版で、同一オリジンの別対象・通常画面への操作を拒み、元の文書の再読込は動いた。保留したHTTPの応答を新runに切り替えた後で解放し、実WebKitが失効の文を表示して、元のrunへの購読が新runへの入力に結び付かないことを確認した。

```text
$ ./scripts/smoke --desktop-agent-webview
 Test Files  2 passed (2)
      Tests  113 passed (113)
$ vue-tsc --noEmit && vite build && node scripts/build-display.mjs
test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
ok the dedicated window painted and sent keys and an image only to the requested real run, then released WebKit and WS
ok authenticated wrong-workspace and stale-run windows neither subscribed nor sent keys
ok the dedicated window recovered the same run after a socket cut and real session revocation without replaying old clipboard data
ok an open dedicated window stayed invalid after its run stopped and a new run replaced it
ok a real run change between status receipt and subscription directly invalidated the dedicated window
ok the native dedicated window blocked same-origin retarget and ordinary pages while permitting reload of its owned document
ok normal WebView launch still opened the ordinary workspace UI
$ PYTHONDONTWRITEBYTECODE=1 /usr/bin/python3 scripts/smoke_desktop_webview.py "$CARGO_TARGET_DIR/release/soda" "$CARGO_TARGET_DIR/release/soda-desktop-webview"
ok GTK WebView runs ordinary Vue login and real PTY keys, then releases WebKit while the server and PTY continue
ok GTK WebView follows same-origin links and refuses cross-origin navigation, redirects, new windows and native IPC
$ PYTHONDONTWRITEBYTECODE=1 /usr/bin/python3 scripts/smoke_desktop_webview_clipboard.py "$CARGO_TARGET_DIR/release/soda" "$CARGO_TARGET_DIR/release/soda-desktop-webview"
ok WebKit saved all four X11 image formats and the exact 16 MiB limit byte-for-byte, with paths and normal keys in the same real PTY
ok no native read without terminal focus and no file, path or fallback key for text-only, invalid or oversized data
ok real Vue received no stale result bytes on pane selection, a freshly painted run, socket replacement or logout
ok delayed bytes cannot enter a replacement document, and closing GTK cancels and reaps a blocked X11 helper
$ /home/asaomaro/.cargo/bin/cargo fmt -- --check && git diff --check HEAD
smoke: pass (exit 0, 4 本)
```

修正後の固定版では129件を再確認した。GTK通知に変更がないため、独立通知の単体・実ウィンドウは前回の固定版の合格を引き継いだ。
