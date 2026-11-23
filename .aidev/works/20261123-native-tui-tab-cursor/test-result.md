# 検証 · Linux TUIの選択ペインのカーソル

実Rustサーバーと通常の管理WSを使い、二つの内側PTYと実外側PTYを接続した。外側PTYのANSIを再現し、選択先の本文の直後にカーソルがあることを直接観測した。

- AC1。初期フォーカスから別のペインへの前進、別ペインが後から出力したときの位置の維持、外側の132×43から108×35へのリサイズを確認した。座標を、画面で観測した本文の行と列で照合した。
- AC2。内側を非表示にした場合、内側で可視でも枠の右端より外にある場合を確かめた。実端末からカーソルモード不明を返すと実カーソルの設定を変えず、選択先のそのセルだけが反転した。選択を変えると前のセルが元の状態になった。
- AC3。読み取り専用の画面に操作カーソルと反転はなかった。操作中の既知・不明両モードで外側の画面・端末属性・シェル入力を復元した。

## 失敗対照

固定候補 `5197fbde` は同じ実PTYの本文を描画しても、選択したペインの最初のカーソルが見えなかった。

```text
AssertionError: outer cursor stayed hidden at P0200
```

修正後の配布ビルドで同じ実試験が合格した。

```text
ok real active cursor followed selection and resize, survived background updates, and hid out of bounds
ok unknown outer mode inverted only the selected cell without claiming the cursor; read-only stayed clear
```

## 外部起動確認

固定候補 `5e1946c0` を別のクリーンなツリーから配布用にビルドした。Rust TUI 59件、実PTYのカーソルと反転、複数入力と閲覧、単一ペイン表示、実X11・Waylandでの複数ペイン画像を含む外部起動7コマンドが合格した。

```text
smoke: 20261123-native-tui-tab-cursor
$ ./scripts/smoke --tui-tab-cursor

running 59 tests
...........................................................
test result: ok. 59 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 2.41s


running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

ok real active cursor followed selection and resize, survived background updates, and hid out of bounds
ok unknown outer mode inverted only the selected cell without claiming the cursor; read-only stayed clear
$ PYTHONDONTWRITEBYTECODE=1 python3 scripts/smoke_terminal_tab_input.py /workspaces/sodashiitsu-rust/target/release/soda
ok 1 actual panes stayed visible during scoped key, UTF-8, paste and selection
ok 9 actual panes stayed visible during scoped key, UTF-8, paste and selection
ok 32 actual panes stayed visible during scoped key, UTF-8, paste and selection
ok a held input reply delayed selection and discarded old queued and physical input
ok logout, transport cut and replacement of a run restored the real TTY without replay
ok a tab with only stopped terminals explained why input was unavailable
ok an 18-column terminal kept the active pane visible before accepting its input
ok a queued tab change stopped input even with bytes already on the physical TTY
$ PYTHONDONTWRITEBYTECODE=1 python3 scripts/smoke_terminal_tab.py /workspaces/sodashiitsu-rust/target/release/soda
ok 1 actual panes shared one WebSocket, drew in different cells and resized locally
ok 9 actual panes shared one WebSocket, drew in different cells and resized locally
ok 32 actual panes shared one WebSocket, drew in different cells and resized locally
ok the management ACK waited for an actual tab pane to be painted on the outer PTY
ok a held first projection blocked every later subscription until confirm, visible paint and ACK
ok two established panes repainted later output in the same cells and kept the same runs through quit
ok a different tab stayed independent, and disconnect, logout, zoom and replaced run restored the outer PTY
$ ./scripts/smoke --tui-terminal-view
ok Linux terminal viewer: inner/outer PTY, cells, cursor, no forwarding, restore on quit, signal and logout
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
$ /home/asaomaro/.cargo/bin/cargo fmt -- --check && git diff --check HEAD
smoke: pass (exit 0, 7 本)
```

## 出力とACKの順序

操作用の実外側PTYの出力を停止し、同じpaneId/runId/sequenceの初回投影を解放して管理WSの確認を待った。カーソルと実描画が停止している間は同じ投影のACKも無かった。Rustの同じ描画・ACK呼び出しでは、カーソルを含む書込みの完了を保留し、同じstampのACKがまだ発行されないことを直接確認した。

別の一時作業ツリーでACKを先にする変更だけを加え、同じ回帰試験が失敗することを確認した。

```text
ACK preceded the cursor write
test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 59 filtered out; finished in 0.00s
```

## 修正後の独立 worktree 検証

固定した `7941f11f` で Rust 60 件と外部 smoke 7 本が通過した。外側PTYの出力停止中に同じ投影のACKが未送信であり、出力再開後に実セル、カーソル、ACKが揃うことも確認した。

```text
smoke: 20261123-native-tui-tab-cursor
$ ./scripts/smoke --tui-tab-cursor

running 60 tests
............................................................
test result: ok. 60 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 2.41s


running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

ok real active cursor followed selection and resize, survived background updates, and hid out of bounds
ok physical output backpressure kept both the active cursor and its exact projection ACK pending
ok unknown outer mode inverted only the selected cell without claiming the cursor; read-only stayed clear
$ PYTHONDONTWRITEBYTECODE=1 python3 scripts/smoke_terminal_tab_input.py /workspaces/sodashiitsu-rust/target/release/soda
ok 1 actual panes stayed visible during scoped key, UTF-8, paste and selection
ok 9 actual panes stayed visible during scoped key, UTF-8, paste and selection
ok 32 actual panes stayed visible during scoped key, UTF-8, paste and selection
ok a held input reply delayed selection and discarded old queued and physical input
ok logout, transport cut and replacement of a run restored the real TTY without replay
ok a tab with only stopped terminals explained why input was unavailable
ok an 18-column terminal kept the active pane visible before accepting its input
ok a queued tab change stopped input even with bytes already on the physical TTY
$ PYTHONDONTWRITEBYTECODE=1 python3 scripts/smoke_terminal_tab.py /workspaces/sodashiitsu-rust/target/release/soda
ok 1 actual panes shared one WebSocket, drew in different cells and resized locally
ok 9 actual panes shared one WebSocket, drew in different cells and resized locally
ok 32 actual panes shared one WebSocket, drew in different cells and resized locally
ok the management ACK waited for an actual tab pane to be painted on the outer PTY
ok a held first projection blocked every later subscription until confirm, visible paint and ACK
ok two established panes repainted later output in the same cells and kept the same runs through quit
ok a different tab stayed independent, and disconnect, logout, zoom and replaced run restored the outer PTY
$ ./scripts/smoke --tui-terminal-view
ok Linux terminal viewer: inner/outer PTY, cells, cursor, no forwarding, restore on quit, signal and logout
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
$ /home/asaomaro/.cargo/bin/cargo fmt -- --check && git diff --check HEAD
smoke: pass (exit 0, 7 本)
```
