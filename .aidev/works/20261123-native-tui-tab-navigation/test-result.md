# テスト結果 · Linux端末で同じワークスペースのタブへ移る

修正版の固定コミット `cbad2017` の外部detached worktreeでrelease成果物を使った。Rust 76件と実行時の観測39件が合格、失敗0件。

## 受け入れ基準ごとの判定

- AC1 合格。実PTYと管理APIで三つのタブの前後、番号、端での折り返し、範囲外を確認した。新しいタブへの入力、全runの継続、保存したフォーカスからの通常再起動、元タブが停止のみの場合も確認した。
- AC2 合格。実外側PTYのTCOOFF中、管理ソケットの実体が切り替わってから文字と貼り付けを打ち、両方のペインの受信ファイルが空のままであることを観測した。再描画・ACK後は新しいrunへ届いた。対象タブ削除、サーバー停止、旧runの入れ替え・ログアウトと再接続経路を再検証した。独立レビューの競合に対して、保存前のズーム変更と別のrunへの交代を実サーバーで照合し、いずれも409で既存状態を保った。
- AC3 合格。切替中の対象削除と終了で外側端末を復元し、指定付きの固定タブでは切替キーが効かず元の宛先に通常キーが届いた。既存の1・9・32ペイン、物理XTerm、引数なし起動も通った。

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

独立レビューの指摘は、隔離worktreeでフォーカス適用の一箇所だけを従来の操作に戻し、同じ実サーバーのテストで再現した。確認後にファイルを固定コミットと同じ内容へ戻した。

```
$ cargo test --locked -p sodashitsu-server --lib private_local_tui_focus_requires
   Compiling sodashitsu-protocol v0.1.0 (/tmp/soda-summary-vue-fixed.IOrvVTub/worktree/crates/protocol)
   Compiling sodashitsu-domain v0.1.0 (/tmp/soda-summary-vue-fixed.IOrvVTub/worktree/crates/domain)
   Compiling sodashitsu-management-client v0.1.0 (/tmp/soda-summary-vue-fixed.IOrvVTub/worktree/crates/management-client)
   Compiling sodashitsu-display v0.1.0 (/tmp/soda-summary-vue-fixed.IOrvVTub/worktree/crates/display)
   Compiling sodashitsu-workspace-files v0.1.0 (/tmp/soda-summary-vue-fixed.IOrvVTub/worktree/crates/workspace-files)
   Compiling sodashitsu-apps v0.1.0 (/tmp/soda-summary-vue-fixed.IOrvVTub/worktree/crates/apps)
   Compiling sodashitsu-artifacts v0.1.0 (/tmp/soda-summary-vue-fixed.IOrvVTub/worktree/crates/artifacts)
   Compiling sodashitsu-schedules v0.1.0 (/tmp/soda-summary-vue-fixed.IOrvVTub/worktree/crates/schedules)
   Compiling sodashitsu-agent-observation v0.1.0 (/tmp/soda-summary-vue-fixed.IOrvVTub/worktree/crates/agent-observation)
   Compiling sodashitsu-agent-usage v0.1.0 (/tmp/soda-summary-vue-fixed.IOrvVTub/worktree/crates/agent-usage)
   Compiling sodashitsu-machines v0.1.0 (/tmp/soda-summary-vue-fixed.IOrvVTub/worktree/crates/machines)
   Compiling sodashitsu-preview-helper v0.1.0 (/tmp/soda-summary-vue-fixed.IOrvVTub/worktree/crates/preview-helper)
   Compiling sodashitsu-tui v0.1.0 (/tmp/soda-summary-vue-fixed.IOrvVTub/worktree/crates/tui)
   Compiling sodashitsu-extension-host v0.1.0 (/tmp/soda-summary-vue-fixed.IOrvVTub/worktree/crates/extension-host)
   Compiling sodashitsu-work-inspection v0.1.0 (/tmp/soda-summary-vue-fixed.IOrvVTub/worktree/crates/work-inspection)
   Compiling sodashitsu-tasks v0.1.0 (/tmp/soda-summary-vue-fixed.IOrvVTub/worktree/crates/tasks)
   Compiling sodashitsu-extension-package v0.1.0 (/tmp/soda-summary-vue-fixed.IOrvVTub/worktree/crates/extension-package)
   Compiling sodashitsu-server v0.1.0 (/tmp/soda-summary-vue-fixed.IOrvVTub/worktree/crates/server)
warning: method `focus_terminal_tab` is never used
   --> crates/server/src/runtime/panes/hub.rs:644:14
    |
277 | impl State {
    | ---------- method in this implementation
...
644 |     async fn focus_terminal_tab(
    |              ^^^^^^^^^^^^^^^^^^
    |
    = note: `#[warn(dead_code)]` (part of `#[warn(unused)]`) on by default

warning: `sodashitsu-server` (lib test) generated 1 warning
    Finished `test` profile [unoptimized + debuginfo] target(s) in 1m 45s
     Running unittests src/lib.rs (/workspaces/sodashiitsu-rust/target/debug/build/sodashitsu-server/4eac0ce5e324e83c/out/sodashitsu_server-4eac0ce5e324e83c)

running 1 test
test runtime::bridge::local_tui::tests::private_local_tui_focus_requires_the_displayed_tab_and_all_running_panes ... FAILED

failures:

---- runtime::bridge::local_tui::tests::private_local_tui_focus_requires_the_displayed_tab_and_all_running_panes stdout ----

thread 'runtime::bridge::local_tui::tests::private_local_tui_focus_requires_the_displayed_tab_and_all_running_panes' (880739) panicked at crates/server/src/runtime/bridge/local_tui/tests.rs:320:9:
unexpected focus response status
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    runtime::bridge::local_tui::tests::private_local_tui_focus_requires_the_displayed_tab_and_all_running_panes

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 1197 filtered out; finished in 0.07s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

## 起動確認

コンパイル行と個別の成功したRustテスト名を省いた同じ実行の出力。新しい入口は `./scripts/smoke --tui-tab-navigation` で起動した。

```
smoke: 20261123-native-tui-tab-navigation
$ ./scripts/smoke --tui-tab-navigation
ok old and new runs received no input while the new outer frame was physically blocked
ok relative and numeric tab selections wrapped, kept run IDs and ignored a missing index
ok a later default TUI opened the saved tab and explicit tabs kept their scope
ok the normal TUI navigated from a stopped tab without forwarding its keys
ok deleting a target during the blocked switch restored the outer terminal without input
ok server shutdown during a blocked switch revoked the view and preserved the outer terminal
$ /home/asaomaro/.cargo/bin/cargo test --locked -p sodashitsu-tui
test result: ok. 69 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 2.41s
$ /home/asaomaro/.cargo/bin/cargo test --locked -p sodashitsu-server --lib private_local_tui -- --test-threads=3
test result: ok. 7 passed; 0 failed; 0 ignored; 0 measured; 1191 filtered out; finished in 0.79s
$ PYTHONDONTWRITEBYTECODE=1 python3 scripts/smoke_terminal_default_launch.py /workspaces/sodashiitsu-rust/target/release/soda
ok non-TTY, nested and invalid state invocations were refused before creating a server
ok the detached child reported startup failure and preserved corrupt native state
ok an existing locked state without a server readiness record failed within the launch deadline
ok SIGTERM cancelled the wait before the TUI changed the terminal
ok two real TTYs shared one detached server, one initial token and the same inner run
ok attaching again reused the same run and SIGTERM restored the outer terminal
ok a later server restored the saved tab and pane under a new run without a new token
ok a missing saved pane left its healthy sibling displayed and able to receive input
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
$ PYTHONDONTWRITEBYTECODE=1 python3 scripts/smoke_terminal_extended_keys.py /workspaces/sodashiitsu-rust/target/release/soda
ok physical XTerm format 1 drove single pane, with exact selected-run input and TTY restoration
ok physical XTerm format 0 drove tab, with exact selected-run input and TTY restoration
ok a physical extended key entered before confirmed paint was discarded instead of replayed
$ PYTHONDONTWRITEBYTECODE=1 python3 scripts/smoke_terminal_tab_input.py /workspaces/sodashiitsu-rust/target/release/soda
ok 1 actual panes stayed visible during scoped key, UTF-8, paste and selection
ok 9 actual panes stayed visible during scoped key, UTF-8, paste and selection
ok 32 actual panes stayed visible during scoped key, UTF-8, paste and selection
ok a held input reply delayed selection and discarded old queued and physical input
ok logout, transport cut and replacement of a run restored the real TTY without replay
ok a tab with only stopped terminals explained why input was unavailable
ok an 18-column terminal kept the active pane visible before accepting its input
ok a queued tab change stopped input even with bytes already on the physical TTY
$ /home/asaomaro/.cargo/bin/cargo fmt -- --check && git diff --check HEAD
smoke: pass (exit 0, 8 本)
```

## 未検証の範囲

この作業はLinuxの通常TUIに限定した。ワークスペース間の移動と他OSは後続。
