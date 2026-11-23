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

## 固定候補での検証

- AC1 合格。グループ順、折りたたみ、名前と番号、選択先の現在のタブ、同じrunと保存フォーカスを実PTYおよび管理APIで確認した。再度通常起動すると保存した作業先を開いた。
- AC2 合格。一覧表示後に手前の作業先を削除しても、表示済みの番号は同じUUIDを選んだ。外側PTYの出力を止めてから通常キーと貼り付けを送っても、元と先のrunに届かなかった。描画後の入力は移動先のrunへ届いた。
- AC3 合格。Esc、無効番号、期限、サイズ変更から元に戻った。稼働端末なしの先でも再度一覧を開けた。対象の削除、サーバーの停止と認証終了、明示タブの範囲を確認した。終了時に外側の端末属性が復元された。

固定候補 `b3495bbb` を独立したdetached worktreeでリリースビルドし、aidev smoke 7コマンドが合格した。Rust 77件、実端末34観測。内訳は新規一覧6、同じ作業先のタブ移動6、引数なし起動8、複数ペインの再接続14。フォーマットと差分検査も合格した。

実行記録 `/tmp/soda-native-tui-workspace-navigation-fixed-b3495bbb.log`。

## 第2回の修正前再現

実PTYで一覧を開き、別の認証済み管理接続から現在の同じrunに通常入力を送り、その出力の到着を端末購読で確認してからサーバーを終了した。固定候補 `b3495bbb` の配布バイナリでは一覧に続く出力がなく、1.5秒以内に元の端末へ戻らなかった。

```
ok the shown number retained the same workspace after a preceding row disappeared
ok Escape, missing number, timeout and resize returned to the original workspace
ok a stopped destination saved focus and could open the chooser again
ok removal of the displayed destination kept focus and restored the outer TTY
ok a new default terminal followed the saved workspace and the same run
ok cancelling the chooser painted the pending update in the original run
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_workspace_navigation.py", line 177, in main
    restored = terminal.until(RESTORE, end, forbidden=b"POSTie", timeout=1.5)
               ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_viewer.py", line 407, in until
    assert ready, f"outer PTY did not display {marker!r}"
           ^^^^^
AssertionError: outer PTY did not display b'\x1b[?1049l\x1b[?25l'

The above exception was the direct cause of the following exception:

Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_workspace_navigation.py", line 190, in <module>
    main(binary)
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_workspace_navigation.py", line 179, in main
    raise AssertionError(f"shutdown after a terminal update, suffix {bytes(terminal.data[end:])!r}") from error
AssertionError: shutdown after a terminal update, suffix b''
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_workspace_navigation.py", line 192, in <module>
    subprocess.run(["unshare", "--user", "--map-root-user", "--mount", "--net", sys.executable,
  File "/usr/lib/python3.12/subprocess.py", line 571, in run
    raise CalledProcessError(retcode, process.args,
subprocess.CalledProcessError: Command '['unshare', '--user', '--map-root-user', '--mount', '--net', '/usr/bin/python3', '/workspaces/sodashiitsu-rust/scripts/smoke_terminal_workspace_navigation.py', '/tmp/soda-native-tui-workspace-b3495bbb-negative', '--isolated']' returned non-zero exit status 1.
```

## 再検証の固定候補

`7d3344e9` を別のdetached worktreeでリリースビルドした。Rust 77件、実端末35観測、aidev smoke 7コマンドすべて成功。取り消し後の保留描画と、更新を受けた状態での終了を実PTYで確認した。後者は元の実行からの新しい描画を一覧に出さず、終了後に外側の端末属性を戻した。

実行記録 `/tmp/soda-native-tui-workspace-navigation-fixed-7d3344e9.log`。
