# 検証 · Linux WebViewの日本語IME入力

固定 `1837a6c6` のリリース版を別作業ツリーで実行した。Fcitx5とMozc、WebKitGTK、Xvfbと物理X11キー、通常の配布Vue、管理WS、実PTYを使った。検証プロセスを非rootのユーザー・ネットワーク・マウント・PID名前空間に置いた。専用PID名前空間の終了後、試験のMozcは残らなかった。

- AC1 合格。実WebKitの端末テキストエリアで信頼済みのCompositionEventを記録した。`nihon` の変換途中は実PTYに文字が届かず、確定後の「日本」はUTF-8として一度だけ届いた。その前後の通常キーも同じrunへ届いた。
- AC2 合格。変換中のネイティブ画像ボタンではX11取得ヘルパーを起動せず、画像が保存されず、パスも送られなかった。確定後はX11選択のPNGと保存ファイルが全バイト一致し、同じrunへファイルパスを入力した。

## 失敗の証跡

修正前の `04753a1b` のバイナリを実IMEで観測した。先に通常キー `a` を送った後のWebKitに途中の変換通知が来ず、確定後に実PTYへ末尾の「本」が重複して届いた。別の対照では変換中に画像取得が走った。

```text
$ SODA_TEST_XVFB=/tmp/soda-xvfb.HSgn9VRA/root/usr/bin/Xvfb PYTHONPATH=/workspaces/sodashiitsu-rust/scripts PYTHONDONTWRITEBYTECODE=1 /usr/bin/python3 /tmp/soda-native-webview-ime-diagnostic.py target/release/soda target/release/soda-desktop-webview
observed preedit [('beforeinput', 'a'), ('input', 'a')] b'a'
observed commit [('beforeinput', 'a'), ('input', 'a'), ('beforeinput', '日本'), ('input', '日本'), ('compositionend', '日本')] b'a\xe6\x97\xa5\xe6\x9c\xac\xe6\x9c\xac'
```

## 別作業ツリーの起動確認

```text
$ ./scripts/smoke --desktop-webview-ime
ok real Fcitx5/Mozc preedit sent no PTY data and explicit commit sent 日本 once to the same run
ok the native image command was inactive during composition and afterwards pasted the exact PNG path
$ PYTHONDONTWRITEBYTECODE=1 /usr/bin/python3 scripts/smoke_desktop_webview.py "$CARGO_TARGET_DIR/release/soda" "$CARGO_TARGET_DIR/release/soda-desktop-webview"
ok GTK WebView runs ordinary Vue login and real PTY keys, then releases WebKit while the server and PTY continue
ok GTK WebView follows same-origin links and refuses cross-origin navigation, redirects, new windows and native IPC
$ PYTHONDONTWRITEBYTECODE=1 /usr/bin/python3 scripts/smoke_desktop_webview_clipboard.py "$CARGO_TARGET_DIR/release/soda" "$CARGO_TARGET_DIR/release/soda-desktop-webview"
ok WebKit saved all four X11 image formats and the exact 16 MiB limit byte-for-byte, with paths and normal keys in the same real PTY
ok no native read without terminal focus and no file, path or fallback key for text-only, invalid or oversized data
ok real Vue received no stale result bytes on pane selection, a freshly painted run, socket replacement or logout
ok delayed bytes cannot enter a replacement document, and closing GTK cancels and reaps a blocked X11 helper
$ PYTHONDONTWRITEBYTECODE=1 /usr/bin/python3 scripts/smoke_desktop_agent_webview.py "$CARGO_TARGET_DIR/release/soda" "$CARGO_TARGET_DIR/release/soda-desktop-webview"
ok the dedicated window painted and sent keys and an image only to the requested real run, then released WebKit and WS
ok authenticated wrong-workspace and stale-run windows neither subscribed nor sent keys
ok the dedicated window recovered the same run after a socket cut and real session revocation without replaying old clipboard data
ok an open dedicated window stayed invalid after its run stopped and a new run replaced it
ok a real run change between status receipt and subscription directly invalidated the dedicated window
ok the native dedicated window blocked same-origin retarget and ordinary pages while permitting reload of its owned document
ok normal WebView launch still opened the ordinary workspace UI
$ /home/asaomaro/.cargo/bin/cargo fmt -- --check && git diff --check HEAD
smoke: pass (exit 0, 5 本)
```

固定候補では失敗なし。15の実環境シナリオを確認した。Linux X11のFcitx5/Mozcを検証した。他のIME、Wayland、他OSは個別に扱う。起動確認 `--desktop-webview-ime` はWebKitGTKとFcitx5/Mozcの入った非root Linux向け。

## R1修正後の失敗対照

別の作業ツリーで `input_method.set_enable_preedit(true)` の1行だけを外し、ネイティブ配布用バイナリと同じソースをdebugビルドした。ソースを復元後に `cmp` と `git diff --exit-code` で照合した。同じリリース版サーバーとVueに、変更しない試験スクリプトを接続した。ローカルの試験用Python依存を読めるよう `PYTHONPATH` を明示した。

```text
$ PYTHONPATH=/home/asaomaro/.local/lib/python3.12/site-packages SODA_TEST_XVFB=/tmp/soda-xvfb.HSgn9VRA/root/usr/bin/Xvfb PYTHONDONTWRITEBYTECODE=1 /usr/bin/python3 scripts/smoke_desktop_webview_ime.py target/release/soda /tmp/soda-ime-negative.xNiNJswS/soda-desktop-webview
    raise AssertionError((events(arrivals), received(project))) from error
AssertionError: ([], b'a')
```

修正版では同じ試験が通った。D-Bus起動前から試験専用HOMEとXDGを設定した。変換中のWebKitから画像POSTは0件で、確定直後にMozcを有効にしたまま貼り付けたところ1件だった。PNGの実バイトと同じPTYへの入力を照合した。

固定候補 `ee578e9d` を外部のクリーンな作業ツリーで再実行した。上記の起動確認5コマンドと15シナリオはすべて通過した。開発者の環境から読むPython依存は明示した。起動したポータルやIMEのユーザーデータは一時ディレクトリに隔離した。
