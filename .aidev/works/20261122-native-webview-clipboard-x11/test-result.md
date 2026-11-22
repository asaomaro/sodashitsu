# 検証 · Linux WebViewの画像ペースト

## 初回の検証

固定候補 `1d24caa5` は隔離作業ツリーの起動確認5本に合格した。PNG・JPEG・GIF・WebPの保存と実PTY入力、古い取得の破棄、子プロセスの回収、実Chromium 10件、既存ネイティブTUIのX11操作を確認した。上限サイズのデコードを別プロセスで測り、現行の中間配列が画面の応答とメモリに与える影響を特定した。

## 失敗の証跡

```text
$ /usr/bin/time -f '%E maxRSS=%MKB' node --expose-gc <16 MiBのBase64をUnicode文字列からバイト列へ変換する比較>
from 16777216 65 1362 ms 453795840
0:01.46 maxRSS=515576KB
loop 16777216 65 51 ms 102641664
0:00.12 maxRSS=112704KB
```

この比較はNodeで変換処理だけを測った。操舵室の常駐量の比較には使わない。実WebKitでは上限ちょうどの画像を追加検証する。

## 最終候補の判定

固定候補 `b1c88b93` のリリース版を別の作業ツリーで検証した。配布HTTPのVueバンドル843,019バイトは、同じ候補の生成資産と全バイトが一致した。SHA-256は `57b48be3dee8b71900df2d5141d720c71391f40766b51983f987a4918ac47d5f`。

- AC1 合格。実X11選択とWebKitGTKで、4形式と上限ちょうどの16 MiB PNGの保存を全バイト照合した。保存パスは指定したrunの実PTYに届いた。通常キーとブラケット付き貼り付けも確認した。
- AC2 合格。明示操作の前と端末からフォーカスを外した後は取得ヘルパーの起動が無かった。画像なし、無効画像、16 MiB超過でファイルとパスは生じなかった。読み取り途中にペイン、run、管理WS、認証、同じURLの別文書を変え、古い結果が届かないことを確認した。GTK窓の閉鎖で保留中の実ヘルパーも回収した。
- AC3 合格。取得にはGTKの操作を使い、従来のChromium画像貼り付け10件とTUIの実X11を再確認した。通常のWebViewの認証、同一オリジン制限、閉鎖と別クライアントの継続も通過した。

## 外部作業ツリーでの起動確認

```text
$ ./scripts/smoke --desktop-webview-clipboard-x11
$ vue-tsc --noEmit
 Test Files  1 passed (1)
      Tests  2 passed (2)
$ vue-tsc --noEmit && vite build && node scripts/build-display.mjs
ok WebKit saved all four X11 image formats and the exact 16 MiB limit byte-for-byte, with paths and normal keys in the same real PTY
ok no native read without terminal focus and no file, path or fallback key for text-only, invalid or oversized data
ok pending native image was discarded on pane selection, a new run, socket replacement and session logout
ok delayed bytes cannot enter a replacement document, and closing GTK cancels and reaps a blocked X11 helper
$ ./scripts/smoke --desktop-webview
$ vue-tsc --noEmit && vite build && node scripts/build-display.mjs
test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
ok GTK WebView runs ordinary Vue login and real PTY keys, then releases WebKit while the server and PTY continue
ok GTK WebView follows same-origin links and refuses cross-origin navigation, redirects, new windows and native IPC
$ ./scripts/smoke --tui-clipboard-x11
ok Linux X11 clipboard: four real formats, ordered PTY paths, fallback, limits, switching and cancellation
$ SODA_SERVER_BIN="$CARGO_TARGET_DIR/release/soda" unshare --user --map-root-user --mount --propagation private --net sh -c 'ip link set lo up && cd web && node node_modules/@playwright/test/cli.js test --config playwright.terminal-clipboard.config.ts'
  10 passed (25.8s)
$ /home/asaomaro/.cargo/bin/cargo fmt -- --check && git diff --check HEAD
smoke: pass (exit 0, 5 本)
```

この候補で失敗した検証は無かった。単体3件、実環境の検証7シナリオ、Chromium 10件の計20件を数えた。Wayland・WSL・他OSのWebView画像操作はこの作業の範囲外。起動手順は既存 `soda-desktop-webview` を使用し、X11/WebKitGTK専用スモークは必要なLinuxライブラリを用意した作業ツリーで実行した。

## 再レビュー修正候補

固定 `f3d3e000` の配布版を別の作業ツリーでビルドした。実Vueを読み込んだWebKitで、結果イベントが持つ画像データの有無をブラウザー側から記録した。新しいrunの描画ACK後に旧読み取りを解放した。実GTKをX11にし、Waylandの環境指定も与えてX11の画像が届くことを確認した。

修正前の配布バイナリにこの試験を掛けた対照の結果は次のとおり。

```text
$ /usr/bin/python3 /tmp/soda-native-webview-clipboard-negative-vue.py target/release/soda target/release/soda-desktop-webview
    assert arrivals == received_events, "the actual Vue document observed stale native image bytes"
AssertionError: the actual Vue document observed stale native image bytes
$ /usr/bin/python3 scripts/smoke_desktop_webview_clipboard.py target/release/soda target/release/soda-desktop-webview
    fixture.until(lambda: len(files(state) - before) == 1)
AssertionError: private fixture deadline
```

```text
$ ./scripts/smoke --desktop-webview-clipboard-x11
$ vue-tsc --noEmit
 Test Files  1 passed (1)
      Tests  2 passed (2)
$ vue-tsc --noEmit && vite build && node scripts/build-display.mjs
ok WebKit saved all four X11 image formats and the exact 16 MiB limit byte-for-byte, with paths and normal keys in the same real PTY
ok no native read without terminal focus and no file, path or fallback key for text-only, invalid or oversized data
ok real Vue received no stale result bytes on pane selection, a freshly painted run, socket replacement or logout
ok delayed bytes cannot enter a replacement document, and closing GTK cancels and reaps a blocked X11 helper
$ ./scripts/smoke --desktop-webview
$ vue-tsc --noEmit && vite build && node scripts/build-display.mjs
test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
ok GTK WebView runs ordinary Vue login and real PTY keys, then releases WebKit while the server and PTY continue
ok GTK WebView follows same-origin links and refuses cross-origin navigation, redirects, new windows and native IPC
$ ./scripts/smoke --tui-clipboard-x11
ok Linux X11 clipboard: four real formats, ordered PTY paths, fallback, limits, switching and cancellation
$ ./scripts/smoke --tui-clipboard-wayland
ok Linux Wayland clipboard: four real formats, ordered PTY paths, fallback, limits, switching and cancellation
$ SODA_SERVER_BIN="$CARGO_TARGET_DIR/release/soda" unshare --user --map-root-user --mount --propagation private --net sh -c 'ip link set lo up && cd web && node node_modules/@playwright/test/cli.js test --config playwright.terminal-clipboard.config.ts'
  10 passed (24.3s)
$ /home/asaomaro/.cargo/bin/cargo fmt -- --check && git diff --check HEAD
smoke: pass (exit 0, 6 本)
```

固定候補の検証は単体5件、実環境8シナリオ、Chromium 10件の計23件に合格した。共有取得の変更に対して、開発バイナリのTUI単体47件も確認した。デスクトップWebViewの画像操作はLinux X11で受け入れた。
