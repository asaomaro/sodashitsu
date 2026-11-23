# テスト結果 · Linux端末で同じワークスペースのタブへ移る

## 失敗の証跡

稼働中のペインが一つもない、保存したタブを表示した場合に、切替キーが効かなかった。停止済みの実ペインと、同じワークスペースにある正常な候補を使って、修正前のデバッグ成果物で再現した。

```
$ PYTHONDONTWRITEBYTECODE=1 python3 scripts/smoke_terminal_tab_navigation.py target/debug/soda
ok old and new runs received no input while the new outer frame was physically blocked
ok relative and numeric tab selections wrapped, kept run IDs and ignored a missing index
ok a later default TUI opened the saved tab and explicit tabs kept their scope
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_tab_navigation.py", line 176, in main
    show_tab(terminal, offset, url, cookie, tabs[1], folders[1])
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_tab_navigation.py", line 80, in show_tab
    terminal.until(project.name.upper().encode(), after)
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_viewer.py", line 407, in until
    assert ready, f"outer PTY did not display {marker!r}"
           ^^^^^
AssertionError: outer PTY did not display b'BRAVO'

The above exception was the direct cause of the following exception:

Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_tab_navigation.py", line 222, in <module>
    main(binary)
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_tab_navigation.py", line 178, in main
    raise AssertionError("tab navigation was unavailable on a saved tab without a running pane") from error
AssertionError: tab navigation was unavailable on a saved tab without a running pane
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_tab_navigation.py", line 224, in <module>
    subprocess.run(["unshare", "--user", "--map-root-user", "--mount", "--net", sys.executable,
  File "/usr/lib/python3.12/subprocess.py", line 571, in run
    raise CalledProcessError(retcode, process.args,
subprocess.CalledProcessError: Command '['unshare', '--user', '--map-root-user', '--mount', '--net', '/usr/bin/python3', '/workspaces/sodashiitsu-rust/scripts/smoke_terminal_tab_navigation.py', '/workspaces/sodashiitsu-rust/target/debug/soda', '--isolated']' returned non-zero exit status 1.
```
