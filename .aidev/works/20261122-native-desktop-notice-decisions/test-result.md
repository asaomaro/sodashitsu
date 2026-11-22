# 検証 · デスクトップ通知の共有判断

固定候補 `2fadce11` を外部の隔離worktreeでビルドした。現行Rust配布のVueを実Chromiumから操作し、別のGTKウィンドウはAT-SPIから観測した。生ログは `/tmp/soda-native-desktop-decisions-fixed-2fadce11.log`。

- AC1。通常のWeb通知で実PTYの待機を先送りし、配布GTKで入力待ちから先送りへ移動した。対応済みで双方から消え、次の待機を両画面に表示した。
- AC2。別ワークスペースの対応済みを共有しても対象の待機を表示した。先送りが保存された実runを停止・再起動し、旧判断を残したまま新runの待機を表示した。古いrevisionと対象IDの不一致をRustの通信試験とプロトコル試験で確認した。
- AC3。初回と再接続で共有結果だけを保留し、先行したlive結果の処理を一致するPongで確認してからGTKを連続観測した。共有結果の保留中は「接続中」が続き、旧行も出なかった。ログアウトとウィンドウの通常終了で所有接続を回収した。

## 配布バイナリの起動確認

```text
$ ./scripts/smoke --desktop-notice-decisions
$ vue-tsc --noEmit
$ vue-tsc --noEmit && vite build && node scripts/build-display.mjs
test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 1.38s
test result: ok. 13 passed; 0 failed; 0 ignored; 0 measured; 110 filtered out; finished in 0.04s
ok native GTK shows real PTY waiting, clears rows, isolates workspaces, and ignores decisions from the replaced run
ok native GTK waits for both feeds on initial and replacement sockets, clears on revocation, and closes only its socket
  1 passed (6.4s)
$ PYTHONDONTWRITEBYTECODE=1 /usr/bin/python3 ./scripts/smoke_notification_state.py "$CARGO_TARGET_DIR/release/soda" "$CARGO_TARGET_DIR/release/sodactl"
ok notifications: real PTY reports, two WS sessions, durable decisions, fresh run after restart
$ /home/asaomaro/.cargo/bin/cargo fmt -- --check && git diff --check HEAD
smoke: pass (exit 0, 3 本)
```

## 共有判断の初回待ちの負対照

一時Cargoパッケージで両方の初回結果が揃う条件だけを外した。元に戻した後は `cmp` と再ビルドおよび実GTKで確認した。

```text
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/scripts/smoke_desktop_notices.py", line 265, in <module>
    main(*paths)
  File "/workspaces/sodashiitsu-rust/scripts/smoke_desktop_notices.py", line 185, in main
    observe_partial(screen, child, watch_server, 1)
  File "/workspaces/sodashiitsu-rust/scripts/smoke_desktop_notices.py", line 115, in observe_partial
    assert CONNECTING in names, f"GTK published before shared reply: {list(names)!r}"
           ^^^^^^^^^^^^^^^^^^^
AssertionError: GTK published before shared reply: ['操舵室の待機通知', '', '入力待ち 0件', '先送り 0件', '閉じる']
A connection to the bus can't be made
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/scripts/smoke_desktop_notices.py", line 268, in <module>
    subprocess.run(["unshare", "--user", "--map-root-user", "--mount", "--propagation", "private",
  File "/usr/lib/python3.12/subprocess.py", line 571, in run
    raise CalledProcessError(retcode, process.args,
subprocess.CalledProcessError: Command '['unshare', '--user', '--map-root-user', '--mount', '--propagation', 'private', '--net', 'dbus-run-session', '--', '/usr/bin/python3', '/workspaces/sodashiitsu-rust/scripts/smoke_desktop_notices.py', '/workspaces/sodashiitsu-rust/target/release/soda', '/workspaces/sodashiitsu-rust/target/release/sodactl', '/tmp/soda-native-desktop-notice-draft.XPAIVpmK/gtk-pilot/target/debug/soda-desktop-partial-negative', '--isolated', 'mnt:[4026532219]', 'net:[4026531840]']' returned non-zero exit status 1.
```
