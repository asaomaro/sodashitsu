# 検証 · Linux TUIの複数ペイン表示と通常入力

実サーバー、通常の認証付き管理WS、外側と各内側の実PTYを使用した。外側PTYから取得したANSIを再現し、全ペインの一意の本文、選択中の見出しと `active` を確認した。

- AC1。1・9・32ペイン。既存のフォーカスを初期対象に使用し、前後の移動と端での折り返しを確認した。他のペインを同じ画面に置いたまま、全ペインの本文が残った。停止ペインだけの場合は `no running pane` を表示し、入力を送らず通常終了した。
- AC2。最初の確認を中継で保留し、描画前の文字は内側PTYとWSに届かなかった。対象のrunへ通常キー・UTF-8の日本語・テキスト貼り付け・通常のCtrl+Vを送った。既送信の応答を中継で保留すると選択は動かず、未送信の文字と待機中に打った文字を破棄した。保留を解除すると選択が進み、次のrunは解除後に打った入力だけを受けた。
- AC3。既送信の応答を保留したまま認証失効・切断・run交代を起こした。元の画面・termios・貼り付け設定を復元し、外側シェルで再入力できた。新しいrunに保留した文字は届かなかった。

## 実PTYの失敗対照

複数ペイン閲覧の配布候補 `0fda2191` は同じスモークの最初の実PTYで対話に入れず失敗した。固定済みの配布候補を使用した。

```text
    baseline = start_probe(terminal)
    baseline = terminal.until(INPUT_QUERY)
AssertionError: outer PTY did not display b'\x1b[?2004$p'
```

実装後の配布ビルドは次の6件に合格した。

```text
ok 1 actual panes stayed visible during scoped key, UTF-8, paste and selection
ok 9 actual panes stayed visible during scoped key, UTF-8, paste and selection
ok 32 actual panes stayed visible during scoped key, UTF-8, paste and selection
ok a held input reply delayed selection and discarded old queued and physical input
ok logout, transport cut and replacement of a run restored the real TTY without replay
ok a tab with only stopped terminals explained why input was unavailable
```

## 外部起動確認

クリーンな別作業ツリーの固定候補 `48c51338` を通常の配布ビルドで実行した。Rust TUI 57件、複数表示の入力と閲覧、単一ペインの表示・入力・巡回・再接続・X11画像入力を含む外部起動8コマンドが合格した。

```text
smoke: 20261122-native-tui-tab-input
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
$ PYTHONDONTWRITEBYTECODE=1 python3 scripts/smoke_terminal_tab.py /workspaces/sodashiitsu-rust/target/release/soda
ok 1 actual panes shared one WebSocket, drew in different cells and resized locally
ok 9 actual panes shared one WebSocket, drew in different cells and resized locally
ok 32 actual panes shared one WebSocket, drew in different cells and resized locally
ok the management ACK waited for an actual tab pane to be painted on the outer PTY
ok a held first projection blocked every later subscription until confirm, visible paint and ACK
ok two established panes repainted later output in the same cells and kept the same runs through quit
ok a different tab stayed independent, and disconnect, logout, zoom and replaced run restored the outer PTY
$ PYTHONDONTWRITEBYTECODE=1 python3 scripts/smoke_terminal_reconnect.py /workspaces/sodashiitsu-rust/target/release/soda
ok view restored the same run with a confirmed paint and discarded old keystrokes
ok input restored the same run after a retry with a confirmed paint and discarded old keystrokes
ok quit restored the surrounding terminal with no available management connection
ok retry-timeout restored the surrounding terminal with no available management connection
ok a replacement projection timed out behind the real confirmation gate without drawing or ACK
ok cutting the socket with an unfinished physical UTF-8 key restored the surrounding terminal
ok reconnect did not renew revoked authentication
ok a moved run identity could not be substituted on reconnect
$ ./scripts/smoke --tui-terminal-view
ok Linux terminal viewer: inner/outer PTY, cells, cursor, no forwarding, restore on quit, signal and logout
$ ./scripts/smoke --tui-terminal-input
ok Linux terminal input: scope, raw keys, paste, response backpressure, discard and restore
$ ./scripts/smoke --tui-pane-cycle
ok Linux pane cycling: local order, scoped input, late failures, recovery and terminal ownership
$ ./scripts/smoke --tui-clipboard-x11
ok Linux X11 clipboard: four real formats, ordered PTY paths, fallback, limits, switching and cancellation
$ /home/asaomaro/.cargo/bin/cargo fmt -- --check && git diff --check HEAD
smoke: pass (exit 0, 8 本)
```

## 最終レビューで見つけた不具合の対照

実PTYで18列の左右2分割を開くと、旧候補 `48c51338` は操作対象の表示が切り落とされた。別の実試験ではプロセスを一時停止し、実TTYの `FIONREAD` に文字が入ったことと、別画面からのズーム変更が実WS中継から送信されたことを確かめて再開した。旧候補はズームを確かめる前に入力を発行した。

```text
    function(soda, tap, narrow, control, url, operator, token, root)
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_tab_input.py", line 227, in narrow_focus
    assert f"input {pane[:8]}" in rows[0], "narrow screen hides the active pane ID"
           ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
AssertionError: narrow screen hides the active pane ID
    function(soda, tap, narrow, control, url, operator, token, root)
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_tab_input.py", line 270, in scope_preempts_input
    assert not requests(tap, first), "sent a key before processing the queued tab change"
           ^^^^^^^^^^^^^^^^^^^^^^^^
AssertionError: sent a key before processing the queued tab change
```

固定候補 `355526cb` の最初の外部試験では、32ペインの狭い枠に長い `active` が残ると仮定した試験が失敗した。選択先の短いIDと先頭の `>` を実画面で確認する条件に直した。

```text
  File "/tmp/soda-summary-vue-fixed.IOrvVTub/worktree/scripts/smoke_terminal_tab_input.py", line 51, in focused
    assert any(f"{pane[:8]} active" in line for line in output["lines"][1:])
           ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
AssertionError
smoke: fail (exit 1, 8 本)
```

固定最終候補 `d2207edd` はRust TUI 57件と外部起動8コマンドが合格した。18列で左右の操作対象を見分けて各実行に入力できた。同時に待機させたWS通知を先に処理し、古いフォーカスへの `pane_input` を送らなかった。配置失効の同じ実試験を別に3回繰り返し、すべて合格した。

```text
smoke: 20261122-native-tui-tab-input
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
$ PYTHONDONTWRITEBYTECODE=1 python3 scripts/smoke_terminal_tab.py /workspaces/sodashiitsu-rust/target/release/soda
ok 1 actual panes shared one WebSocket, drew in different cells and resized locally
ok 9 actual panes shared one WebSocket, drew in different cells and resized locally
ok 32 actual panes shared one WebSocket, drew in different cells and resized locally
ok the management ACK waited for an actual tab pane to be painted on the outer PTY
ok a held first projection blocked every later subscription until confirm, visible paint and ACK
ok two established panes repainted later output in the same cells and kept the same runs through quit
ok a different tab stayed independent, and disconnect, logout, zoom and replaced run restored the outer PTY
$ PYTHONDONTWRITEBYTECODE=1 python3 scripts/smoke_terminal_reconnect.py /workspaces/sodashiitsu-rust/target/release/soda
ok view restored the same run with a confirmed paint and discarded old keystrokes
ok input restored the same run after a retry with a confirmed paint and discarded old keystrokes
ok quit restored the surrounding terminal with no available management connection
ok retry-timeout restored the surrounding terminal with no available management connection
ok a replacement projection timed out behind the real confirmation gate without drawing or ACK
ok cutting the socket with an unfinished physical UTF-8 key restored the surrounding terminal
ok reconnect did not renew revoked authentication
ok a moved run identity could not be substituted on reconnect
$ ./scripts/smoke --tui-terminal-view
ok Linux terminal viewer: inner/outer PTY, cells, cursor, no forwarding, restore on quit, signal and logout
$ ./scripts/smoke --tui-terminal-input
ok Linux terminal input: scope, raw keys, paste, response backpressure, discard and restore
$ ./scripts/smoke --tui-pane-cycle
ok Linux pane cycling: local order, scoped input, late failures, recovery and terminal ownership
$ ./scripts/smoke --tui-clipboard-x11
ok Linux X11 clipboard: four real formats, ordered PTY paths, fallback, limits, switching and cancellation
$ /home/asaomaro/.cargo/bin/cargo fmt -- --check && git diff --check HEAD
smoke: pass (exit 0, 8 本)
```
