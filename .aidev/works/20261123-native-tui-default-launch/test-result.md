# テスト結果 · Linuxで引数なしのsodaを起動する

修正版の固定コミット `0f37444c` の外部detached worktreeでrelease成果物を使った。Rust 77件と、実行時の観測15件が合格、失敗0件。

## 受け入れ基準ごとの判定

- AC1 合格。新しいXDGディレクトリを用意し実端末から起動した。子のPIDとSID・PGIDが一致し、TUIは別SIDだった。実ブラウザー用トークンで通常HTTPログインし、作業ディレクトリと内側PTYへ届いた入力を照合した。
- AC2 合格。実端末2台から同じrootを開き、子サーバー1台、ワークスペース1件、ペイン1件、トークンを表示した実端末1台を確認した。両端末から同じrunへ打鍵した。通常終了・SIGTERM後の再接続で同じrun、サーバー再起動後に同じpane・tabの新しいrunを確認した。元のフォーカス先のcwdを外した場合は停止表示となり、同じタブの正常なペインに打鍵できた。
- AC3 合格。非TTY、入れ子、不正なroot、壊れた現在形式、ロック競合の15秒期限、待機中SIGTERM、TTYの復元を確認した。公開TCPから初期タブ用の経路に届かないことを確認し、既存の明示サーバーとローカル・URL指定のTUIを再確認した。

## 失敗の証跡

固定コミットの起動確認には失敗がなかった。予備の実PTY試験では、二つ目の端末のモード問い合わせに応答する前に一つ目の初回描画を待っていた。二つ目のカーソルモード確認が期限を過ぎた。この試験は両端末の問い合わせへ並行して応答するよう更新した。

```
$ PYTHONDONTWRITEBYTECODE=1 python3 scripts/smoke_terminal_default_launch.py target/debug/soda
ok non-TTY, nested and invalid state invocations were refused before creating a server
ok the detached child reported startup failure and preserved corrupt native state
ok an existing locked state without a server readiness record failed within the launch deadline
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_default_launch.py", line 237, in <module>
    main(binary)
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_default_launch.py", line 229, in main
    concurrent(soda, root, xdg / "sodashitsu-rust", environment)
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_default_launch.py", line 131, in concurrent
    leave(b, start_b, attrs_b)
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_default_launch.py", line 82, in leave
    restored(terminal, start, attrs, 0, owned=True)
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_input.py", line 86, in restored
    end = terminal.until(leave, start)
          ^^^^^^^^^^^^^^^^^^^^^^^^^^^^
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_viewer.py", line 407, in until
    assert ready, f"outer PTY did not display {marker!r}"
           ^^^^^
AssertionError: outer PTY did not display b'\x1b[?1049l\x1b[?25l'
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_default_launch.py", line 239, in <module>
    subprocess.run(["unshare", "--user", "--map-root-user", "--mount", "--propagation", "private",
  File "/usr/lib/python3.12/subprocess.py", line 571, in run
    raise CalledProcessError(retcode, process.args,
subprocess.CalledProcessError: Command '['unshare', '--user', '--map-root-user', '--mount', '--propagation', 'private', '--pid', '--fork', '--kill-child', '--mount-proc', '--net', '/usr/bin/python3', '/workspaces/sodashiitsu-rust/scripts/smoke_terminal_default_launch.py', '/workspaces/sodashiitsu-rust/target/debug/soda', '--isolated', 'mnt:[4026532219]', 'net:[4026531840]', 'pid:[4026532221]']' returned non-zero exit status 1.
```

独立レビューの指摘を追加試験として固定リリースで再現した。

```
$ PYTHONDONTWRITEBYTECODE=1 python3 scripts/smoke_terminal_default_launch.py target/release/soda
ok non-TTY, nested and invalid state invocations were refused before creating a server
ok the detached child reported startup failure and preserved corrupt native state
ok an existing locked state without a server readiness record failed within the launch deadline
ok SIGTERM cancelled the wait before the TUI changed the terminal
ok two real TTYs shared one detached server, one initial token and the same inner run
ok attaching again reused the same run and SIGTERM restored the outer terminal
ok a later server restored the saved tab and pane under a new run without a new token
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_default_launch.py", line 259, in restart_with_missing_project
    start = enter(terminal)
            ^^^^^^^^^^^^^^^
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_default_launch.py", line 75, in enter
    start = start_probe(terminal)
            ^^^^^^^^^^^^^^^^^^^^^
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_input.py", line 74, in start_probe
    baseline = terminal.until(INPUT_QUERY)
               ^^^^^^^^^^^^^^^^^^^^^^^^^^^
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_viewer.py", line 407, in until
    assert ready, f"outer PTY did not display {marker!r}"
           ^^^^^
AssertionError: outer PTY did not display b'\x1b[?2004$p'

During handling of the above exception, another exception occurred:

Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_default_launch.py", line 303, in <module>
    main(binary)
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_default_launch.py", line 295, in main
    restart_with_missing_project(soda, root / "partial-restart", environment, shell)
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_default_launch.py", line 262, in restart_with_missing_project
    raise AssertionError("one missing pane aborted startup before showing its healthy sibling")
AssertionError: one missing pane aborted startup before showing its healthy sibling
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_default_launch.py", line 305, in <module>
    subprocess.run(["unshare", "--user", "--map-root-user", "--mount", "--propagation", "private",
  File "/usr/lib/python3.12/subprocess.py", line 571, in run
    raise CalledProcessError(retcode, process.args,
subprocess.CalledProcessError: Command '['unshare', '--user', '--map-root-user', '--mount', '--propagation', 'private', '--pid', '--fork', '--kill-child', '--mount-proc', '--net', '/usr/bin/python3', '/workspaces/sodashiitsu-rust/scripts/smoke_terminal_default_launch.py', '/workspaces/sodashiitsu-rust/target/release/soda', '--isolated', 'mnt:[4026532219]', 'net:[4026531840]', 'pid:[4026532221]']' returned non-zero exit status 1.
```

## 起動確認

コンパイル行と個別の成功したRustテスト名を省いた同じ実行の出力。新しい入口のrelease実行は `./scripts/smoke --tui-default-launch` に追加した。

```
smoke: 20261123-native-tui-default-launch
$ ./scripts/smoke --tui-default-launch
ok non-TTY, nested and invalid state invocations were refused before creating a server
ok the detached child reported startup failure and preserved corrupt native state
ok an existing locked state without a server readiness record failed within the launch deadline
ok SIGTERM cancelled the wait before the TUI changed the terminal
ok two real TTYs shared one detached server, one initial token and the same inner run
ok attaching again reused the same run and SIGTERM restored the outer terminal
ok a later server restored the saved tab and pane under a new run without a new token
ok a missing saved pane left its healthy sibling displayed and able to receive input
$ /home/asaomaro/.cargo/bin/cargo test --locked -p sodashitsu-server --bin soda
test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
$ /home/asaomaro/.cargo/bin/cargo test --locked -p sodashitsu-server --lib private_local_tui -- --test-threads=3
test result: ok. 6 passed; 0 failed; 0 ignored; 0 measured; 1191 filtered out; finished in 0.76s
$ /home/asaomaro/.cargo/bin/cargo test --locked -p sodashitsu-server --lib distinguishes_missing_root_from_wrong_file_types
test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 1196 filtered out; finished in 0.00s
$ /home/asaomaro/.cargo/bin/cargo test --locked -p sodashitsu-tui
test result: ok. 66 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 2.41s
$ PYTHONDONTWRITEBYTECODE=1 python3 scripts/smoke_terminal_local_attach.py /workspaces/sodashiitsu-rust/target/release/soda
ok the redirected CLI rejected before allocating a session
ok private local TUI drew, typed, switched and pasted the PNG without TCP or a persisted grant
ok a copied record in another state root could not mint a session
ok a second real server had a separate session and SIGTERM restored the outer TTY
ok a clean exit with a paused server did not leave a durable grant
ok the stopped server could not be attached and the first server stayed running
$ PYTHONDONTWRITEBYTECODE=1 python3 scripts/smoke_terminal_input.py /workspaces/sodashiitsu-rust/target/release/soda
ok Linux terminal input: scope, raw keys, paste, response backpressure, discard and restore
$ /home/asaomaro/.cargo/bin/cargo fmt -- --check && git diff --check HEAD
smoke: pass (exit 0, 8 本)
```

## 未検証の範囲

ここではLinuxの現行形式の状態と同じOSユーザーで運用する手元のサーバーを扱った。他OSとHTTPSのTUI自動接続は対象外。
