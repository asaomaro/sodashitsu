# 検証 · Linux TUIの複数ペインの再接続

Rustサーバー、隔離状態、通常の管理HTTP・WSと、実際の内側・外側PTYを使った。試験側の中継だけで対象WSを切り、観測したANSIから外側の画面を再現した。

- AC1。読み取り専用と操作用で1・9・32ペインを確かめた。一つの新管理WSに同じpaneId/runIdの購読・確認・ACKが順に現れ、実PTYの本文が各枠に戻ることを確認した。共有フォーカスを別ペインに変えてもローカル選択、カーソルと入力先が戻り、別のタブのズームが同じ接続待ちに混ざらないことを観測した。
- AC2。復帰時のHTTP応答を保留した間と、最後の確認を保留した間に文字・ローカル切替・テキスト貼り付けを入れた。全投影後の新しい文字だけが選択中の実PTYに届き、管理WSの入力要求も同じrunだった。部分UTF-8、未確定の更新、入力応答・画像の保留中に通信を切る既存シナリオでは、復元後のシェルと管理WS、対象の実PTYで入力の再送がないことを確かめた。
- AC3。復帰中の認証失効、ズーム変更、run交代、接続期限、キー終了で、置き換え購読と古い本文の再描画がないことを確認した。外側PTYのモード、画面とシェルへの入力を照合した。

## 失敗対照

固定候補 `7941f11f` のビルドは、1ペインの管理WSを中継で切ると同じタブを表示せず、外側端末に `management connection closed or unavailable` が出た。同じ1・9・32ペインの実PTY試験をT1のビルドで動かし、すべて同じrunを再購読して描画・ACKした。

```text
AssertionError: outer PTY rendered b'management connection closed or unavailable' before restoration
ok 1 real read-only panes reconnected, confirmed and ACKed
ok 9 real read-only panes reconnected, confirmed and ACKed
ok 32 real read-only panes reconnected, confirmed and ACKed
```

## 固定コミットの外部検証

固定した `fd966117` でRust 60件と外部スモーク9コマンドが通過した。

```text
smoke: 20261123-native-tui-tab-reconnect
$ ./scripts/smoke --tui-tab-reconnect

running 60 tests
............................................................
test result: ok. 60 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 2.42s


running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

ok 1 actual read-only panes restored the same runs after the management socket cut
ok 1 actual interactive panes restored the same runs after the management socket cut
ok 9 actual read-only panes restored the same runs after the management socket cut
ok 9 actual interactive panes restored the same runs after the management socket cut
ok 32 actual read-only panes restored the same runs after the management socket cut
ok 32 actual interactive panes restored the same runs after the management socket cut
ok a partial UTF-8 character at disconnection left the TTY without replay
ok quit during recovery restored the original TTY with no replacement subscriptions
ok timeout during recovery restored the original TTY with no replacement subscriptions
ok logout during recovery restored the original TTY with no replacement subscriptions
ok zoom during recovery restored the original TTY with no replacement subscriptions
ok run during recovery restored the original TTY with no replacement subscriptions
ok cutting an uncommitted update did not paint, acknowledge or reconnect
$ PYTHONDONTWRITEBYTECODE=1 python3 scripts/smoke_terminal_tab_cursor.py /workspaces/sodashiitsu-rust/target/release/soda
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
ok changes to another tab stayed independent during reconnection, and logout, zoom and replaced run restored the outer PTY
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
smoke: pass (exit 0, 9 本)
```

## 最後の確認応答と入力の再開

9ペインの操作用の復帰で、選択ペインが先に描かれてから、最後の別ペインの同じpaneId/runId/sequenceの確定応答を管理WSから送った。外側PTYの実出力を止め、稼働中の端末が打鍵を読み取ったことを `FIONREAD` で確かめた。その間は最後の本文、同じ投影のACK、入力要求が出なかった。出力再開後、すべての新しい本文とACKを観測し、後から入力した `RESTORED` だけが選択された実PTYに届いた。

別の一時worktreeで入力を最後の確認応答直後に有効化する対照版を作り、三回とも受信が以下の値になって回帰試験が落ちることを確認した。

```text
inner PTY bytes with input enabled before ACK: b'AFTER CONFIRM BEFORE DRAW'
AssertionError
```

製品ソースと依存が `fd966117` と同じことをGitで照合し、その固定リリース（SHA-256 `1ecb8c91e01d4f418d205ff18cb31cd5da67c81638b43f44363ac2b90bea5a12`）を使った。`1e8c41b2` の外部スモーク9コマンドが通過した。

最後の試験の進行順だけを調整した固定候補 `17023495` でも、最新の実PTYスイートと整形・差分検証が通過した。

```text
smoke: 20261123-native-tui-tab-reconnect
$ PYTHONDONTWRITEBYTECODE=1 python3 scripts/smoke_terminal_tab_reconnect.py /tmp/soda-tui-tab-reconnect-pre-r2.6AH7ZeeE/soda
ok 1 actual read-only panes restored the same runs after the management socket cut
ok 1 actual interactive panes restored the same runs after the management socket cut
ok 9 actual read-only panes restored the same runs after the management socket cut
ok 9 actual interactive panes restored the same runs after the management socket cut
ok no input or matching ACK passed while the last confirmed frame was physically blocked
ok 32 actual read-only panes restored the same runs after the management socket cut
ok 32 actual interactive panes restored the same runs after the management socket cut
ok a partial UTF-8 character at disconnection left the TTY without replay
ok quit during recovery restored the original TTY with no replacement subscriptions
ok timeout during recovery restored the original TTY with no replacement subscriptions
ok logout during recovery restored the original TTY with no replacement subscriptions
ok zoom during recovery restored the original TTY with no replacement subscriptions
ok run during recovery restored the original TTY with no replacement subscriptions
ok cutting an uncommitted update did not paint, acknowledge or reconnect
$ /home/asaomaro/.cargo/bin/cargo fmt -- --check && git diff --check HEAD
smoke: pass (exit 0, 2 本)
```
