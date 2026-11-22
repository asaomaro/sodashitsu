# 検証 · Linux端末の日本語IME入力

固定候補 `39bb12c3` の配布バイナリをクリーンな別作業ツリーで起動した。Linux X11のXvfb、GTK VTE 0.76.0、Fcitx5 5.1.7、Mozc 2.28.4715.102を使った。通常の設定に触れず、D-Bus、XDG、マウント、ネットワーク、PID、実サーバー状態を隔離した。

- AC1。VTEの画面に実ペインが表示され、同じ通常管理WSの描画ACKを受けた後、物理キー相当の `a` がVTEの確定とペインに現れた。
- AC2。Fcitx5でフォーカスを確認してMozcを有効にした。変換時にD-Busで「日本」の候補を確認したが、新規のVTEの確定、管理WSの入力、ペインのバイトは増えなかった。EnterでVTEが「日本」を一度確定し、同じペイン・runの実PTYがそのUTF-8だけを受け取った。
- AC3。変換を閉じた後の物理キー `z` とrunを照合した。VTEのRust子が終了コード0で閉じ、別の管理接続から同じ実行に `POST` を入力できた。

```text
$ ./scripts/smoke --tui-japanese-ime
ok GTK VTE 0.76.0 painted the selected run and forwarded a physical key
ok real Fcitx5/Mozc preedit sent no terminal input and Enter committed 日本 once to the same run
ok ordinary keys continued after IME, and the same pane stayed live after the VTE child exited
$ ./scripts/smoke --desktop-webview-ime
ok real Fcitx5/Mozc preedit sent no PTY data and explicit commit sent 日本 once to the same run
ok the native image command was inactive during composition and afterwards pasted the exact PNG path
$ ./scripts/smoke --tui-terminal-input
$ /home/asaomaro/.cargo/bin/cargo fmt -- --check && git diff --check HEAD
smoke: pass (exit 0, 4 本)
```
