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

## 外部起動確認

固定候補 `58c16ea3` を別のクリーンなツリーから配布用にビルドした。双方の実クリップボードと実PTY、Rust TUI 57件、既存の単一ペインX11・Wayland、複数ペインの読み取り専用と通常入力を含む7コマンドが合格した。

```text
smoke: 20261123-native-tui-tab-clipboard
$ ./scripts/smoke --tui-tab-clipboard-x11
ok actual PNG used the visible run, kept key order, discarded a held path on switching, and fell back on text
ok selecting another pane and quitting both reaped the actual pending clipboard helper
ok logout, disconnect and a replaced run discarded delayed image paths and restored the original TTY
ok Linux X11 multipane clipboard
$ ./scripts/smoke --tui-tab-clipboard-wayland
ok actual PNG used the visible run, kept key order, discarded a held path on switching, and fell back on text
ok selecting another pane and quitting both reaped the actual pending clipboard helper
ok logout, disconnect and a replaced run discarded delayed image paths and restored the original TTY
ok Linux Wayland multipane clipboard
$ ./scripts/smoke --tui-tab-input

running 57 tests
.........................................................
test result: ok. 57 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 2.41s


running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

ok 1 actual panes stayed visible during scoped key, UTF-8, paste and selection
ok 9 actual panes stayed visible during scoped key, UTF-8, paste and selection
ok 32 actual panes stayed visible during scoped key, UTF-8, paste and selection
ok a held input reply delayed selection and discarded old queued and physical input
ok logout, transport cut and replacement of a run restored the real TTY without replay
ok a tab with only stopped terminals explained why input was unavailable
ok an 18-column terminal kept the active pane visible before accepting its input
ok a queued tab change stopped input even with bytes already on the physical TTY
$ ./scripts/smoke --tui-clipboard-x11
ok Linux X11 clipboard: four real formats, ordered PTY paths, fallback, limits, switching and cancellation
$ ./scripts/smoke --tui-clipboard-wayland
ok Linux Wayland clipboard: four real formats, ordered PTY paths, fallback, limits, switching and cancellation
$ PYTHONDONTWRITEBYTECODE=1 python3 scripts/smoke_terminal_tab.py /workspaces/sodashiitsu-rust/target/release/soda
ok 1 actual panes shared one WebSocket, drew in different cells and resized locally
ok 9 actual panes shared one WebSocket, drew in different cells and resized locally
ok 32 actual panes shared one WebSocket, drew in different cells and resized locally
ok the management ACK waited for an actual tab pane to be painted on the outer PTY
ok a held first projection blocked every later subscription until confirm, visible paint and ACK
ok two established panes repainted later output in the same cells and kept the same runs through quit
ok a different tab stayed independent, and disconnect, logout, zoom and replaced run restored the outer PTY
$ /home/asaomaro/.cargo/bin/cargo fmt -- --check && git diff --check HEAD
smoke: pass (exit 0, 7 本)
```

## 最終レビューの失敗対照

固定候補 `58c16ea3` で画像保存応答を中継に保留した。外側TTYの一回の読み取り長256バイトを使い、最後のCtrl+Bを読み終えてからHTTP応答を返し、後続のTabを別の読み取りに回した。旧候補は選択キーが完了する前に画像のパスを送った。

```text
8:    assert not requests(tap, first), "image path was sent before the split switch key finished"
10:AssertionError: image path was sent before the split switch key finished
```

固定修正版 `5197fbde` では、Ctrl+BとTabを別々に読ませても、両環境で途中のHTTP応答を選択キーの完了まで保留し、古い実行へのパスを送らなかった。接頭キーを放置したときは既存の3秒期限で進むことをデコーダーの回帰で確認した。Wayland試験はDISPLAYを外し、X11補助の誤起動も検出する。Rust TUI 58件と外部起動7コマンドが合格した。

```text
smoke: 20261123-native-tui-tab-clipboard
$ ./scripts/smoke --tui-tab-clipboard-x11
ok actual PNG used the visible run, kept key order, discarded a held path on switching, and fell back on text
ok an available HTTP image waited for a split selection key and its path was discarded
ok selecting another pane and quitting both reaped the actual pending clipboard helper
ok logout, disconnect and a replaced run discarded delayed image paths and restored the original TTY
ok Linux X11 multipane clipboard
$ ./scripts/smoke --tui-tab-clipboard-wayland
ok actual PNG used the visible run, kept key order, discarded a held path on switching, and fell back on text
ok an available HTTP image waited for a split selection key and its path was discarded
ok selecting another pane and quitting both reaped the actual pending clipboard helper
ok logout, disconnect and a replaced run discarded delayed image paths and restored the original TTY
ok Linux Wayland multipane clipboard
$ ./scripts/smoke --tui-tab-input

running 58 tests
..........................................................
test result: ok. 58 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 2.41s


running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

ok 1 actual panes stayed visible during scoped key, UTF-8, paste and selection
ok 9 actual panes stayed visible during scoped key, UTF-8, paste and selection
ok 32 actual panes stayed visible during scoped key, UTF-8, paste and selection
ok a held input reply delayed selection and discarded old queued and physical input
ok logout, transport cut and replacement of a run restored the real TTY without replay
ok a tab with only stopped terminals explained why input was unavailable
ok an 18-column terminal kept the active pane visible before accepting its input
ok a queued tab change stopped input even with bytes already on the physical TTY
$ ./scripts/smoke --tui-clipboard-x11
ok Linux X11 clipboard: four real formats, ordered PTY paths, fallback, limits, switching and cancellation
$ ./scripts/smoke --tui-clipboard-wayland
ok Linux Wayland clipboard: four real formats, ordered PTY paths, fallback, limits, switching and cancellation
$ PYTHONDONTWRITEBYTECODE=1 python3 scripts/smoke_terminal_tab.py /workspaces/sodashiitsu-rust/target/release/soda
ok 1 actual panes shared one WebSocket, drew in different cells and resized locally
ok 9 actual panes shared one WebSocket, drew in different cells and resized locally
ok 32 actual panes shared one WebSocket, drew in different cells and resized locally
ok the management ACK waited for an actual tab pane to be painted on the outer PTY
ok a held first projection blocked every later subscription until confirm, visible paint and ACK
ok two established panes repainted later output in the same cells and kept the same runs through quit
ok a different tab stayed independent, and disconnect, logout, zoom and replaced run restored the outer PTY
$ /home/asaomaro/.cargo/bin/cargo fmt -- --check && git diff --check HEAD
smoke: pass (exit 0, 7 本)
```
