# 検証 · Linuxデスクトップのエージェント待機

固定候補 `39591350` を外部の隔離worktreeでビルドした。Xvfb・名前空間・認証を分離したD-Busと実Rustサーバで、GTKのウィンドウと日本語ラベルをAT-SPIから観測した。生ログは `/tmp/soda-native-desktop-notices-fixed-39591350.log`。

- AC1。二つのローカルワークスペースの実PTYから固定版と同じフックで待機を発行し、対象の一行が表示された。待機の解消、stop/startとrun IDの交代、別ワークスペースの除外を確認した。
- AC2。応答を保留した間の接続中、正常な待機と件数、実TCP断、再接続と新watch、ログアウトによる認証失効を観測した。遅い表示側が旧行を消す前に再接続しないことを実TCPで確認し、旧watchと古いrevisionの更新が表示を変えないことも確認した。
- AC3。画面の閉じるボタンを操作し、所有する接続の終端と別セッション・PTYの継続を確認した。画面と診断への認証情報の表示はなく、管理の送信は読み取り専用の通知購読だけだった。

## 配布バイナリの起動確認

```text
$ ./scripts/smoke --desktop-notices
test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 1.25s
test result: ok. 11 passed; 0 failed; 0 ignored; 0 measured; 110 filtered out; finished in 0.09s
ok native GTK shows real PTY waiting, clearing, run replacement and workspace isolation
ok native GTK drops obsolete rows on real disconnect and revocation, restores the live subscription, and closes only its socket
$ /home/asaomaro/.cargo/bin/cargo test --locked --offline -p sodashitsu-management-client -p sodashitsu-tui
test result: ok. 7 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 47 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 2.41s
$ ./scripts/smoke --tui-terminal-view
ok Linux terminal viewer: inner/outer PTY, cells, cursor, no forwarding, restore on quit, signal and logout
$ ./scripts/smoke --tui-terminal-input
ok Linux terminal input: scope, raw keys, paste, response backpressure, discard and restore
$ ./scripts/smoke --tui-clipboard-x11
ok Linux X11 clipboard: four real formats, ordered PTY paths, fallback, limits, switching and cancellation
$ /home/asaomaro/.cargo/bin/cargo fmt -- --check && git diff --check HEAD
smoke: pass (exit 0, 6 本)
```

## 表示側を止めた再接続の負対照

GTKの確認を待つ処理だけを分離した検証用Cargoパッケージで外して再ビルドした。修正を戻した後は `cmp` と再ビルドで確認した。

```text
running 1 test
test notices::tests::only_the_current_socket_watch_and_revision_can_publish_rows ... FAILED

failures:

---- notices::tests::only_the_current_socket_watch_and_revision_can_publish_rows stdout ----

thread 'notices::tests::only_the_current_socket_watch_and_revision_can_publish_rows' (3468713) panicked at src/notices.rs:448:13:
the GUI has not yet cleared the previous rows
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    notices::tests::only_the_current_socket_watch_and_revision_can_publish_rows

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 1 filtered out; finished in 1.05s

error: test failed, to rerun pass `--lib`
```
