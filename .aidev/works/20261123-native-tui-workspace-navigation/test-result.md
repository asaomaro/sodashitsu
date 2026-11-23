# テスト結果 · Linux端末でワークスペースを番号で選ぶ

## 失敗の証跡

一覧を開いた状態で稼働サーバーを終了すると、選択中の画面が接続の再開待ちへ進んだ。元の候補を保持している間は通常のアイドル再接続から除外する。

```
$ PYTHONDONTWRITEBYTECODE=1 python3 scripts/smoke_terminal_workspace_navigation.py target/debug/soda
ok the shown number retained the same workspace after a preceding row disappeared
ok Escape, missing number, timeout and resize returned to the original workspace
ok a stopped destination saved focus and could open the chooser again
ok removal of the displayed destination kept focus and restored the outer TTY
ok a new default terminal followed the saved workspace and the same run
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_workspace_navigation.py", line 159, in main
    restored = terminal.until(RESTORE, end)
               ^^^^^^^^^^^^^^^^^^^^^^^^^^^^
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_viewer.py", line 407, in until
    assert ready, f"outer PTY did not display {marker!r}"
           ^^^^^
AssertionError: outer PTY did not display b'\x1b[?1049l\x1b[?25l'

The above exception was the direct cause of the following exception:

Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_workspace_navigation.py", line 172, in <module>
    main(binary)
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_workspace_navigation.py", line 161, in main
    raise AssertionError(f"shutdown suffix {bytes(terminal.data[end:])!r}") from error
AssertionError: shutdown suffix b'\x1b[?25l\x1b[0m\x1b[2J\x1b[1;1HReconnecting to the same tab'
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_workspace_navigation.py", line 174, in <module>
    subprocess.run(["unshare", "--user", "--map-root-user", "--mount", "--net", sys.executable,
  File "/usr/lib/python3.12/subprocess.py", line 571, in run
    raise CalledProcessError(retcode, process.args,
subprocess.CalledProcessError: Command '['unshare', '--user', '--map-root-user', '--mount', '--net', '/usr/bin/python3', '/workspaces/sodashiitsu-rust/scripts/smoke_terminal_workspace_navigation.py', '/workspaces/sodashiitsu-rust/target/debug/soda', '--isolated']' returned non-zero exit status 1.
```
