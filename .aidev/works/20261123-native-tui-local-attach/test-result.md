# テスト結果 · LinuxのTUIから手元の稼働サーバーへ接続

固定コミット `a16f2fc4` を作業ブランチ外のdetached worktreeに置き、release成果物で確認した。Rust 82件、実行時の観測23件、失敗0件。整形と差分の検査も通過した。

## 受け入れ基準ごとの判定

- AC1 合格。隔離した二つの実サーバーのうち、指定したstate dirの実行だけを操作した。loopbackを無効にし独立したTCP接続も失敗する状態で、描画、打鍵、同じタブ内の切替、X11のPNGが選択先の実PTYに届いた。
- AC2 合格。別rootにコピーした記録、停止済みサーバー、別の実カーネルUIDを拒否した。応答未受領と受領後のEOFで失効させた。両方の枠の上限と、アップグレード後の管理接続枠の保持を確認した。
- AC3 合格。非TTYは発行前に拒否した。サーバーをSIGSTOPしている間のTUI終了後に認証情報が保存されないことを確認し、別サーバーへの実接続ではSIGTERM後に端末属性を復元した。既存の明示URLの閲覧・入力から、1・9・32ペインの再接続を確認した。

## 失敗の証跡

最初の固定コミット自体の起動確認は通過した。その後、独立レビューで見つかった終了の競合を追加試験で再現した。

```
$ SODA_TEST_XVFB=/tmp/soda-xvfb.HSgn9VRA/root/usr/bin/Xvfb PYTHONDONTWRITEBYTECODE=1 python3 scripts/smoke_terminal_local_attach.py target/release/soda
ok the redirected CLI rejected before allocating a session
ok private local TUI drew, typed, switched and pasted the PNG without TCP and revoked its own session
ok a copied record in another state root could not mint a session
ok a second real server had a separate session and SIGTERM restored the outer TTY
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_local_attach.py", line 186, in <module>
    active(soda)
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_local_attach.py", line 172, in active
    exit_with_paused_server(soda, root, first)
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_local_attach.py", line 152, in exit_with_paused_server
    assert current == baseline, f"local terminal grant was persisted: baseline={baseline}, after exit={current}"
           ^^^^^^^^^^^^^^^^^^^
AssertionError: local terminal grant was persisted: baseline=1, after exit=2
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_local_attach.py", line 188, in <module>
    subprocess.run(["unshare", "--user", "--map-root-user", "--mount", "--propagation", "private", "--net",
  File "/usr/lib/python3.12/subprocess.py", line 571, in run
    raise CalledProcessError(retcode, process.args,
subprocess.CalledProcessError: Command '['unshare', '--user', '--map-root-user', '--mount', '--propagation', 'private', '--net', '/usr/bin/python3', '/workspaces/sodashiitsu-rust/scripts/smoke_terminal_local_attach.py', '/workspaces/sodashiitsu-rust/target/release/soda', '--isolated', 'mnt:[4026532219]', 'net:[4026531840]']' returned non-zero exit status 1.
```

## 起動確認

依存のコンパイル行と個別の成功したRustテスト名を省いた、同じ起動確認の出力。追加入口は既存のsmokeスクリプトの `--tui-local-attach` でreleaseから実行した。

```
smoke: 20261123-native-tui-local-attach
$ ./scripts/smoke --tui-local-attach
ok the redirected CLI rejected before allocating a session
ok private local TUI drew, typed, switched and pasted the PNG without TCP or a persisted grant
ok a copied record in another state root could not mint a session
ok a second real server had a separate session and SIGTERM restored the outer TTY
ok a clean exit with a paused server did not leave a durable grant
ok the stopped server could not be attached and the first server stayed running
$ docker run --rm --pull=never --network none --read-only --tmpfs /tmp:rw,exec --mount type=bind,source=/tmp/soda-summary-vue-fixed.IOrvVTub/worktree/scripts/smoke_local_terminal_uid.py,target=/uid.py,readonly --mount type=bind,source=/workspaces/sodashiitsu-rust/target/release/soda,target=/usr/local/bin/soda,readonly -e PYTHONDONTWRITEBYTECODE=1 python:3.12-slim-trixie@sha256:5e2bdb1b0d542d5039cffb8181c65930093949194a65c365dfb1b0fe13a4fa5b python /uid.py /usr/local/bin/soda
ok the real listener denied a different kernel UID and granted its owner only
$ /home/asaomaro/.cargo/bin/cargo test --locked -p sodashitsu-protocol --features json local_tui
test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 123 filtered out; finished in 0.00s
$ /home/asaomaro/.cargo/bin/cargo test --locked -p sodashitsu-management-client -p sodashitsu-tui
test result: ok. 9 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 65 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 2.41s
$ /home/asaomaro/.cargo/bin/cargo test --locked -p sodashitsu-server --lib private_local_tui -- --test-threads=3
test result: ok. 5 passed; 0 failed; 0 ignored; 0 measured; 1190 filtered out; finished in 0.54s
$ PYTHONDONTWRITEBYTECODE=1 python3 scripts/smoke_terminal_viewer.py /workspaces/sodashiitsu-rust/target/release/soda
ok Linux terminal viewer: inner/outer PTY, cells, cursor, no forwarding, restore on quit, signal and logout
$ PYTHONDONTWRITEBYTECODE=1 python3 scripts/smoke_terminal_input.py /workspaces/sodashiitsu-rust/target/release/soda
ok Linux terminal input: scope, raw keys, paste, response backpressure, discard and restore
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
$ /home/asaomaro/.cargo/bin/cargo fmt -- --check && git diff --check HEAD
smoke: pass (exit 0, 9 本)
```

## 未検証の範囲

他OSと、引数なしでサーバーを起動する経路はこの作業の範囲外。LinuxのUID境界は隔離コンテナの2 UIDで確認した。
