# 検証 · Linux TUIの拡張形式のキー入力

固定TypeScriptの `decode.ts` と `encode.ts` を照合し、数字・文字のCtrl、Shift、Alt、タブ、Esc、Backspaceの期待列を同じ意味で比較した。

- AC1。隔離X11で実XTerm 390を使い、`formatOtherKeys=1` を単一ペイン、`0` を複数ペインで試した。実X11の打鍵と実外側PTYに入った拡張列、管理WSのpaneId/runId、内側PTYの受信バイトを照合した。実際のAlt、CtrlとShiftに加え、矢印と「日本」のテキスト貼り付けを確認した。
- AC2。修飾なしの組み合わせと拡張Ctrl+Bで終了、選択と逆選択を行った。画像が利用可能な状態で追加Shift付きCtrl+Vは制御バイトになり、同じrunへの拡張Ctrl+Vは実PNGを保存し、同じrunに保存パスを入力した。追加Shift付きCtrl+Bはアプリへの制御バイトになった。端末応答、不正コードポイントと未対応フィールドを破棄した。
- AC3。二形式の分割点、表示確定前に始まった列と途中のバイトを単体試験した。実XTermで最初の複数ペインの確認を保留し、その前の物理Ctrl+Aが内側PTYや管理WSに出ず、復帰後にも再送されないことを確認した。選択を変えた後のrun、実TTYの属性と通常画面への復元を確認した。

## 失敗対照

修正前の固定製品では、実XTermのCtrl+Aが外側にCSI uとして届き、内側にも拡張列のまま渡った。

```text
AssertionError: real XTerm sent CSI u and the inner PTY got b'\x1b[97;5u', expected Ctrl+A
```

XTermとxdotoolは作業フォルダー外に展開し、実X11は他の作業から分離した。実XTermには既存のPTY masterを渡し、端末リレーが記録した実際の入力と出力を判定に使った。

## 外部作業ツリーの固定検証

固定コミット `64b89e5a` のRust 64件と外部スモーク9コマンドが合格した。

```text
smoke: 20261123-native-tui-extended-keys
$ ./scripts/smoke --tui-extended-keys

running 64 tests
................................................................
test result: ok. 64 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 2.41s


running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

ok physical XTerm format 1 drove single pane, with exact selected-run input and TTY restoration
ok physical XTerm format 0 drove tab, with exact selected-run input and TTY restoration
$ PYTHONDONTWRITEBYTECODE=1 python3 scripts/smoke_terminal_input.py /workspaces/sodashiitsu-rust/target/release/soda
ok Linux terminal input: scope, raw keys, paste, response backpressure, discard and restore
$ PYTHONDONTWRITEBYTECODE=1 python3 scripts/smoke_terminal_tab_input.py /workspaces/sodashiitsu-rust/target/release/soda
ok 1 actual panes stayed visible during scoped key, UTF-8, paste and selection
ok 9 actual panes stayed visible during scoped key, UTF-8, paste and selection
ok 32 actual panes stayed visible during scoped key, UTF-8, paste and selection
ok a held input reply delayed selection and discarded old queued and physical input
ok logout, transport cut and replacement of a run restored the real TTY without replay
ok a tab with only stopped terminals explained why input was unavailable
ok an 18-column terminal kept the active pane visible before accepting its input
ok a queued tab change stopped input even with bytes already on the physical TTY
$ PYTHONDONTWRITEBYTECODE=1 python3 scripts/smoke_terminal_tab_reconnect.py /workspaces/sodashiitsu-rust/target/release/soda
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
$ PYTHONDONTWRITEBYTECODE=1 python3 scripts/smoke_terminal_cycle.py /workspaces/sodashiitsu-rust/target/release/soda
ok Linux pane cycling: local order, scoped input, late failures, recovery and terminal ownership
$ PYTHONDONTWRITEBYTECODE=1 python3 scripts/smoke_terminal_tab_clipboard.py /workspaces/sodashiitsu-rust/target/release/soda
ok actual PNG used the visible run, kept key order, discarded a held path on switching, and fell back on text
ok an available HTTP image waited for a split selection key and its path was discarded
ok selecting another pane and quitting both reaped the actual pending clipboard helper
ok logout, disconnect and a replaced run discarded delayed image paths and restored the original TTY
ok Linux X11 multipane clipboard
$ PYTHONDONTWRITEBYTECODE=1 python3 scripts/smoke_terminal_tab_clipboard.py /workspaces/sodashiitsu-rust/target/release/soda --wayland
ok actual PNG used the visible run, kept key order, discarded a held path on switching, and fell back on text
ok an available HTTP image waited for a split selection key and its path was discarded
ok selecting another pane and quitting both reaped the actual pending clipboard helper
ok logout, disconnect and a replaced run discarded delayed image paths and restored the original TTY
ok Linux Wayland multipane clipboard
$ PYTHONDONTWRITEBYTECODE=1 python3 scripts/smoke_terminal_viewer.py /workspaces/sodashiitsu-rust/target/release/soda
ok Linux terminal viewer: inner/outer PTY, cells, cursor, no forwarding, restore on quit, signal and logout
$ /home/asaomaro/.cargo/bin/cargo fmt -- --check && git diff --check HEAD
smoke: pass (exit 0, 9 本)
```

製品ソースが同じ `20927e71` の別作業ツリーで、確定前の実XTerm打鍵を含む最新試験も合格した。

```text
ok physical XTerm format 1 drove single pane, with exact selected-run input and TTY restoration
ok physical XTerm format 0 drove tab, with exact selected-run input and TTY restoration
ok a physical extended key entered before confirmed paint was discarded instead of replayed
```

## 引数付きCSI uの修正後

修正前の実XTermと実PTYで、不正な拡張列が直後の日本語と一緒に内側へ流れる失敗を確認した。分割読み込みの単体対照でも、通常キーの前に不正な列が一件余分に出た。

```text
  left: [Key([27, 91, 59, 53, 117]), Key([120])]
 right: [Key([120])]
```

修正版 `3b78f6e1` のRust 65件と外部スモーク9本に合格した。

```text
smoke: 20261123-native-tui-extended-keys
$ ./scripts/smoke --tui-extended-keys

running 65 tests
.................................................................
test result: ok. 65 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 2.41s


running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

ok physical XTerm format 1 drove single pane, with exact selected-run input and TTY restoration
ok physical XTerm format 0 drove tab, with exact selected-run input and TTY restoration
ok a physical extended key entered before confirmed paint was discarded instead of replayed
$ PYTHONDONTWRITEBYTECODE=1 python3 scripts/smoke_terminal_input.py /workspaces/sodashiitsu-rust/target/release/soda
ok Linux terminal input: scope, raw keys, paste, response backpressure, discard and restore
$ PYTHONDONTWRITEBYTECODE=1 python3 scripts/smoke_terminal_tab_input.py /workspaces/sodashiitsu-rust/target/release/soda
ok 1 actual panes stayed visible during scoped key, UTF-8, paste and selection
ok 9 actual panes stayed visible during scoped key, UTF-8, paste and selection
ok 32 actual panes stayed visible during scoped key, UTF-8, paste and selection
ok a held input reply delayed selection and discarded old queued and physical input
ok logout, transport cut and replacement of a run restored the real TTY without replay
ok a tab with only stopped terminals explained why input was unavailable
ok an 18-column terminal kept the active pane visible before accepting its input
ok a queued tab change stopped input even with bytes already on the physical TTY
$ PYTHONDONTWRITEBYTECODE=1 python3 scripts/smoke_terminal_tab_reconnect.py /workspaces/sodashiitsu-rust/target/release/soda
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
$ PYTHONDONTWRITEBYTECODE=1 python3 scripts/smoke_terminal_cycle.py /workspaces/sodashiitsu-rust/target/release/soda
ok Linux pane cycling: local order, scoped input, late failures, recovery and terminal ownership
$ PYTHONDONTWRITEBYTECODE=1 python3 scripts/smoke_terminal_tab_clipboard.py /workspaces/sodashiitsu-rust/target/release/soda
ok actual PNG used the visible run, kept key order, discarded a held path on switching, and fell back on text
ok an available HTTP image waited for a split selection key and its path was discarded
ok selecting another pane and quitting both reaped the actual pending clipboard helper
ok logout, disconnect and a replaced run discarded delayed image paths and restored the original TTY
ok Linux X11 multipane clipboard
$ PYTHONDONTWRITEBYTECODE=1 python3 scripts/smoke_terminal_tab_clipboard.py /workspaces/sodashiitsu-rust/target/release/soda --wayland
ok actual PNG used the visible run, kept key order, discarded a held path on switching, and fell back on text
ok an available HTTP image waited for a split selection key and its path was discarded
ok selecting another pane and quitting both reaped the actual pending clipboard helper
ok logout, disconnect and a replaced run discarded delayed image paths and restored the original TTY
ok Linux Wayland multipane clipboard
$ PYTHONDONTWRITEBYTECODE=1 python3 scripts/smoke_terminal_viewer.py /workspaces/sodashiitsu-rust/target/release/soda
ok Linux terminal viewer: inner/outer PTY, cells, cursor, no forwarding, restore on quit, signal and logout
$ /home/asaomaro/.cargo/bin/cargo fmt -- --check && git diff --check HEAD
smoke: pass (exit 0, 9 本)
```
