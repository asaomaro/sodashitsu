# 検証 · Linux TUIの複数ペインでの画像貼り付け

隔離したXvfbと一座席のヘッドレスSway、配布用Rustサーバーと外側・内側の実PTYを使った。二つのペインの本文と選択表示を外側PTYで観測し、通常の管理WSの描画後ACKを確認した。

- AC1。実クリップボードのPNGを既存のHTTPで保存し、選択したrunへの保存パスと保存されたPNGのバイトを照合した。テキストのみのクリップボードでは通常のCtrl+Vと後続キーが選択したrunへ届いた。
- AC2。HTTP 201の応答を中継で保留すると、後から打ったキーは先へ進まなかった。解除後はキー・画像パス・キーの順で同じ実行へ届いた。別の保留中に選択を変えると、解除後も旧・新どちらにも画像パスや保留キーが届かなかった。
- AC3。取得用プロセスを稼働させた状態で切替と終了を行い、いずれも実プロセスが回収された。実保存応答を保留して失効・切断・run交代を行い、画像のパスを送らず、外側PTYの画面・端末属性・元のシェル入力が復元した。

## 失敗対照

通常入力の固定配布候補 `d2207edd` は、実クリップボードにPNGがある状態で画像のHTTP 201へ進まなかった。

```text
AssertionError: actual image upload did not reach HTTP 201
```

現在の配布ビルドの実X11とWaylandは次の結果だった。

```text
ok actual PNG used the visible run, kept key order, discarded a held path on switching, and fell back on text
ok selecting another pane and quitting both reaped the actual pending clipboard helper
ok logout, disconnect and a replaced run discarded delayed image paths and restored the original TTY
ok Linux X11 multipane clipboard
ok actual PNG used the visible run, kept key order, discarded a held path on switching, and fell back on text
ok selecting another pane and quitting both reaped the actual pending clipboard helper
ok logout, disconnect and a replaced run discarded delayed image paths and restored the original TTY
ok Linux Wayland multipane clipboard
```
