# テスト結果 · Linux端末版のX11画像貼り付け

## 実際に観測したこと

- AC1。隔離XvfbのX11選択領域に実際のxclipでPNG・JPEG・GIF・WebPを格納した。操作用のsodaを外側実PTYで起動し、Ctrl+Vの前後のキー、HTTPに保存した同じ画像のバイト、同じ内側PTYへ渡ったパスを照合した。ペイン側のブラケットペーストの有無も確認した。
- AC2。テキスト選択、SSH、TCP形式のDISPLAY、補助プロセスの2秒期限では同じPTYへCtrl+Vが届いた。無効形式および16MiB超過では状態を表示し、新しい画像保存と入力がなかった。外側の実TTY出力を止めて投影を保留しても、期限で補助プロセスのPIDが消えた。
- AC3。実HTTP201の応答を保留したまま巡回、実行再起動、ログアウトを実行した。管理WSと二つの内側PTYで、旧画像パスと待機したキーが送られないことを確認した。
- AC-I1。外側の実TTYで拒否表示と巡回、補助プロセス実行中のCtrl+B q、復元後にシェルが入力を受け取れることを確認した。

## 失敗の証跡

修正前の負対照と横断点検の再現出力を保存した。

```text
$ /home/asaomaro/.cargo/bin/cargo test --locked --offline -p sodashitsu-tui --lib clipboard::tests::reaps_a_real_helper_before_returning_from_cancel
Compiling sodashitsu-tui v0.1.0 (/workspaces/sodashiitsu-rust/crates/tui)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 2.33s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-tui/587b68c730e93506/out/sodashitsu_tui-587b68c730e93506)

running 1 test
test clipboard::tests::reaps_a_real_helper_before_returning_from_cancel ... FAILED

failures:

---- clipboard::tests::reaps_a_real_helper_before_returning_from_cancel stdout ----

thread 'clipboard::tests::reaps_a_real_helper_before_returning_from_cancel' (3205467) panicked at crates/tui/src/clipboard.rs:232:9:
assertion failed: !std::path::Path::new(&process).exists()
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    clipboard::tests::reaps_a_real_helper_before_returning_from_cancel

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 43 filtered out; finished in 0.01s

error: test failed, to rerun pass `-p sodashitsu-tui --lib`
```

```text
$ SODA_TEST_XVFB=/tmp/soda-xvfb.HSgn9VRA/root/usr/bin/Xvfb PYTHONDONTWRITEBYTECODE=1 python3 scripts/smoke_terminal_clipboard.py /tmp/soda-native-tui-clipboard-baseline/soda
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_clipboard.py", line 244, in <module>
    main(soda)
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_clipboard.py", line 152, in main
    left, paste, right = sent(tap, start, 3)
                         ^^^^^^^^^^^^^^^^^^^
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_clipboard.py", line 88, in sent
    fixture.until(lambda: len(requests(tap, start)) >= count)
  File "/workspaces/sodashiitsu-rust/scripts/smoke_machine_ssh.py", line 34, in until
    assert time.monotonic() < deadline, 'private fixture deadline'
           ^^^^^^^^^^^^^^^^^^^^^^^^^^^
AssertionError: private fixture deadline
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_clipboard.py", line 246, in <module>
    subprocess.run(["unshare", "--user", "--map-root-user", "--mount", "--net", sys.executable,
  File "/usr/lib/python3.12/subprocess.py", line 571, in run
    raise CalledProcessError(retcode, process.args,
subprocess.CalledProcessError: Command '['unshare', '--user', '--map-root-user', '--mount', '--net', '/usr/bin/python3', '/workspaces/sodashiitsu-rust/scripts/smoke_terminal_clipboard.py', '/tmp/soda-native-tui-clipboard-baseline/soda', '--isolated', 'mnt:[4026532219]', 'net:[4026531840]']' returned non-zero exit status 1.
```

```text
$ SODA_TEST_XVFB=/tmp/soda-xvfb.HSgn9VRA/root/usr/bin/Xvfb PYTHONDONTWRITEBYTECODE=1 python3 scripts/smoke_terminal_clipboard.py /tmp/soda-native-tui-clipboard-blocked-baseline/soda
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_clipboard.py", line 281, in <module>
    main(soda)
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_clipboard.py", line 267, in main
    assert not marker.exists()
           ^^^^^^^^^^^^^^^^^^^
AssertionError
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_clipboard.py", line 283, in <module>
    subprocess.run(["unshare", "--user", "--map-root-user", "--mount", "--propagation", "private", "--net", sys.executable,
  File "/usr/lib/python3.12/subprocess.py", line 571, in run
    raise CalledProcessError(retcode, process.args,
subprocess.CalledProcessError: Command '['unshare', '--user', '--map-root-user', '--mount', '--propagation', 'private', '--net', '/usr/bin/python3', '/workspaces/sodashiitsu-rust/scripts/smoke_terminal_clipboard.py', '/tmp/soda-native-tui-clipboard-blocked-baseline/soda', '--isolated', 'mnt:[4026532219]', 'net:[4026531840]']' returned non-zero exit status 1.
```

```text
$ SODA_TEST_XVFB=/tmp/soda-xvfb.HSgn9VRA/root/usr/bin/Xvfb PYTHONPATH=scripts PYTHONDONTWRITEBYTECODE=1 python3 /tmp/soda-native-tui-clipboard-blocked-baseline/smoke.py /tmp/soda-native-tui-clipboard-blocked-baseline/soda
Traceback (most recent call last):
  File "/tmp/soda-native-tui-clipboard-blocked-baseline/smoke.py", line 281, in <module>
    main(soda)
  File "/tmp/soda-native-tui-clipboard-blocked-baseline/smoke.py", line 259, in main
    fixture.until(lambda: not process.exists(), timeout=1.3)
  File "/workspaces/sodashiitsu-rust/scripts/smoke_machine_ssh.py", line 34, in until
    assert time.monotonic() < deadline, 'private fixture deadline'
           ^^^^^^^^^^^^^^^^^^^^^^^^^^^
AssertionError: private fixture deadline
Traceback (most recent call last):
  File "/tmp/soda-native-tui-clipboard-blocked-baseline/smoke.py", line 283, in <module>
    subprocess.run(["unshare", "--user", "--map-root-user", "--mount", "--propagation", "private", "--net", sys.executable,
  File "/usr/lib/python3.12/subprocess.py", line 571, in run
    raise CalledProcessError(retcode, process.args,
subprocess.CalledProcessError: Command '['unshare', '--user', '--map-root-user', '--mount', '--propagation', 'private', '--net', '/usr/bin/python3', '/tmp/soda-native-tui-clipboard-blocked-baseline/smoke.py', '/tmp/soda-native-tui-clipboard-blocked-baseline/soda', '--isolated', 'mnt:[4026532219]', 'net:[4026531840]']' returned non-zero exit status 1.
```

## 起動確認

外部のdetached worktreeの固定候補 `d18fe6ee` でTUI単体46件、端末配信14件、配布バイナリの実PTYシナリオ4本が合格した。フォーマット・差分チェックを含む起動確認7コマンドに成功した。管理WSの61秒実時間試験は既受入のため通常セットの対象外。完全な出力は `/tmp/soda-native-tui-clipboard-fixed-d18fe6ee.log`。

```text
$ cd /tmp/soda-summary-vue-fixed.IOrvVTub/worktree && ./scripts/smoke --tui-clipboard-x11
ok Linux X11 clipboard: four real formats, ordered PTY paths, fallback, limits, switching and cancellation
$ cd /tmp/soda-summary-vue-fixed.IOrvVTub/worktree && ./scripts/smoke --tui-pane-cycle
ok Linux pane cycling: local order, scoped input, late failures, recovery and terminal ownership
$ cd /tmp/soda-summary-vue-fixed.IOrvVTub/worktree && ./scripts/smoke --tui-terminal-input
ok Linux terminal input: scope, raw keys, paste, response backpressure, discard and restore
$ cd /tmp/soda-summary-vue-fixed.IOrvVTub/worktree && ./scripts/smoke --tui-terminal-view
ok Linux terminal viewer: inner/outer PTY, cells, cursor, no forwarding, restore on quit, signal and logout
$ cd /tmp/soda-summary-vue-fixed.IOrvVTub/worktree && /home/asaomaro/.cargo/bin/cargo fmt -- --check && git diff --check HEAD
smoke: pass (exit 0, 7 本)
```

## 未検証の範囲

ローカルLinux X11の画像入力に限る。Wayland、SSH接続元、他OS、ドラッグしたファイル、画像描画、質問と通知は親T9.03で扱う。起動確認は既存の `soda tui --input` を呼ぶ `scripts/smoke --tui-clipboard-x11` で実Xvfbを使う。既定の起動確認リストはXvfbやユーザー名前空間を要求しないため、この環境依存の確認は対象を明示して実行した。
