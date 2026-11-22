# 検証 · Linuxの待機通知からエージェント端末を開く

固定候補 `4eac03f1` の配布用バイナリを、別のクリーンな作業ツリーで実行した。待機窓は実GTKのアクセシビリティツリーで操作し、エージェント窓は実WebKitと現行Vueで通常ログインした。管理WSの中継で呼出先と送受信を観測し、実PTYのカレントディレクトリに書かれた結果と照合した。新しい試験の表示、ネットワーク、マウント、PID、D-Busとそのユーザーデータを隔離した。

- AC1。入力待ちと先送りの両方から、選んだワークスペース・ペイン・runで一度ずつ起動した。通常ログイン前に端末購読がなく、ログイン後は該当runの購読を一件だけ観測した。実キーを同じPTYだけに送り、共有判断の内容を照合した。
- AC2。確認応答を保留し、対応済み、実入力による待機解消、run交代、接続交代、認証失効、通知窓を閉じた場合を試した。再操作による確認の重複がなく、古い応答からWebViewへの移動が起きなかった。
- AC3。待機中にWebViewの実子やアプリのHTTP取得がなかった。実行引数は数値ループバックのURLと対象の完全なUUIDで、子プロセス環境に `SODA_SESSION` がなかった。先に専用窓、または通知窓を閉じ、各自のWSだけが閉じた。通知窓を閉じた後も、同じ専用窓から同じ実PTYへ入力できた。同梱ファイルが無い場合はGTKの状態表示を観測した。

## 実行したコマンド

```text
$ ./scripts/smoke --desktop-notice-open
ok GTK opened waiting and deferred rows on demand with exact IDs and an independent login; either window closed without the other
ok late confirmation started no WebView after resolution, PTY input, a new run, a replaced socket or GTK closure
ok a revoked notice session started no WebView, and GTK reported a missing companion executable
$ ./scripts/smoke --desktop-notice-decisions
ok native GTK shows real PTY waiting, clears rows, isolates workspaces, and ignores decisions from the replaced run
ok native GTK waits for both feeds on initial and replacement sockets, clears on revocation, and closes only its socket
  1 passed (12.2s)
$ PYTHONDONTWRITEBYTECODE=1 /usr/bin/python3 scripts/smoke_desktop_agent_webview.py "$CARGO_TARGET_DIR/release/soda" "$CARGO_TARGET_DIR/release/soda-desktop-webview"
ok the dedicated window painted and sent keys and an image only to the requested real run, then released WebKit and WS
ok normal WebView launch still opened the ordinary workspace UI
$ /home/asaomaro/.cargo/bin/cargo fmt -- --check && git diff --check HEAD
smoke: pass (exit 0, 4 本)
```

4コマンドとも成功した。Rustの通知4件と通知プロトコル13件、実Chromium1件、GTKとWebKit・PTYの実環境試験を確認した。対象はLinuxのローカル接続とX11で検証した。

## 競合修正の失敗対照

固定 `adcde284` の別作業ツリーで、送信時の共有判断の照合条件だけを無効にして再ビルドした。クライアントはどちらも同じ現行の確認方法を使う。サーバー内の送信前保留点で対応済みを別の実WSから確定し、通知窓のWSには肯定応答が先に届くことを確認した。対象ファイルはビルド後に復元し、`cmp` と `git diff --exit-code` で確認した。

```text
$ cargo test --offline --locked -p sodashitsu-server --lib notification_open_refuses_resolved_before_the_decision_event_can_reach_the_socket
assertion \`left == right\` failed: {"id":3,"result":{"notice":{"kind":"waiting","notice_id":"34a8466b-7341-43f3-b778-eb830811b1c1"}}}
  left: Null
 right: Object {"code": String("notification_changed")}
```

## 固定修正候補の再検証

`d417b444` の別作業ツリーで、通知WSの実サーバーテスト、通知からの起動、既存のWeb・GTK共有通知、専用窓、書式の5コマンドが通過した。通知WSのテスト10件に送信前保留で競合を確定する回帰試験を含む。非ゼロで終了する同梱バイナリを実際に起動し、GTKで異常終了の表示と子の回収を確認した。

```text
test notification_open_refuses_resolved_before_the_decision_event_can_reach_the_socket ... ok
test result: ok. 10 passed; 0 failed
ok a revoked session started no WebView, and GTK reported a missing or unsuccessfully exited companion
smoke: pass (exit 0, 5 本)
```

## 同梱窓の異常終了表示の失敗対照

同じ確認方法を使う修正前の通知バイナリ `adcde284` をクリーンな別作業ツリーでビルドした。現行の同じGTK試験 `scripts/smoke_desktop_notice_open.py` を、同じサーバー、専用窓、どう起動しても実行後に7を返す試験用の同梱バイナリで実行した。先行する通常の起動、遅着、同梱ファイルが無い対照は通り、非ゼロ終了の表示条件で失敗した。固定修正版では、引数の確認を実GTKの表示後に行う同じスクリプトに通過した。

```text
AssertionError: expected ('端末ウィンドウが異常終了しました。',) and absence of ('端末ウィンドウを起動できませんでした。',); observed ['操舵室の待機通知', '', '入力待ち 1件', 'ペイン 55a19951  実行 a9d52cfe', '端末を開く 55a19951 a9d52cfe', '先送り 0件', '閉じる']
ok a revoked session started no WebView, and GTK reported a missing or unsuccessfully exited companion
```
