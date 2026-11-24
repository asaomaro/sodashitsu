# テスト結果 · 端末版からworktree分岐先への最初の知らせを選ぶ

## 受け入れ基準

- [x] AC1。実端末で既定オフ、選択後の取消と初期値への復帰、同時入力と出力保留中のEnterの破棄、描画後の新しいEnterで一度だけ開始することを確認した。実Gitの候補と位置、狭い画面の頁送り、未選択時に開始フラグを送らないことも確認した。
- [x] AC2。配布版の外側PTYから操作し、子の許可待ちまでは通知0バイト、許可後の子に一組のブラケットペーストとEnterを確認した。本文の確定worktreeと元のリポジトリ、通知後の通常入力を確認した。開始接続の最終応答を保留し、表示を別タブの別物理接続へ替えてから応答を通した。照会と通知は同じ開始接続に残り、操作UUIDと子のworkspace・pane・runが一致した。
- [x] AC3。開始側の物理接続だけを切り、結果を確認できない旨の表示後も子の端末に通常入力が届き、再送と別接続での再照会が0回であることを確認した。通知が未確定のまま退出すると、外側PTYを復元した後に確認不能と確定済みの作成パスが残った。既存の開始結果不明では予定パスと復元を確認した。
- [x] AC4。固定候補 `46787608` の配布用 `soda` と `sodactl`、実Gitと内外PTY、同一UIDの通常管理WebSocketを使用した。切断と配送遅延の試験は隔離したUnixソケットを中継し、資格の発行・処理・入力は実サーバーで行った。固定旧版では、同じ分岐確認で通知の選択を表示できなかった。

## 実行

- `cargo test --locked -p sodashitsu-tui --lib` は98件。
- 固定配布版の登録スモークは、同じ場所への分岐、従来のworktree分岐、通知の選択・未選択・表示切替・開始側切断・退出の7本。
- `git diff --check`、`sh -n scripts/smoke`、関連Pythonのコンパイル確認。

```text
ok TUI first notice: cancellation, guarded confirmation and one framed paste after permission
ok TUI first notice: initial off omits the flag, writes zero bytes and keeps ordinary input
ok TUI first notice: delayed receipt reaches new display on the original start socket
ok TUI first notice: cutting the start socket keeps ordinary input and never retries
ok TUI first notice: exit restores the outer TTY and reports the unknown receipt
smoke: pass (exit 0, 7 本)
```

## 負の対照

入力を止めて再描画する箇所だけを外して配布バイナリを再ビルドすると、同じ実PTY試験が確認前の開始を観測した。ソースを復元し `cmp` で一致を確認した。

```text
    at = terminal.until(b"[ ] First notice (Ctrl+N)", at, forbidden=b"Starting worktree fork")
         ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
AssertionError: outer PTY rendered b'Starting worktree fork' before restoration
```

長い作成パスを通知結果より先に表示する形で、80列のテストが失敗した。ソースを復元し `cmp` で一致を確認した。

```text
test view::tab::agent_fork::notice::tests::notice_result_and_reason_precede_the_long_checkout_path ... FAILED
assertion failed: result[..80].contains("First notice skipped (paths could not be included safely)")
test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 97 filtered out; finished in 0.00s
```

通知の選択がない固定旧版で同じ試験を動かした。

```text
AssertionError: outer PTY did not display b'[ ] First notice (Ctrl+N)'
```

## 端末の範囲

Linuxの実PTYに、許可画面と入力欄を再現するClaude Codeの試験プロセスを起動した。実際のClaude Codeアカウントへの接続は検証範囲に含めていない。

## 最終レビュー後の回帰試験

旧候補 `46787608` で、送信済みの応答を受けて開始用ソケットが閉じた直後に、外側PTYを出力保留したまま表示用ソケットだけを切断した。表示の再接続後、送信済みの結果が画面から欠落した。

```text
    verify_first_notice(root, project, terminal, url, cookie, pane, session, at, start, attrs, mode, tap)
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_agent_fork.py", line 327, in verify_first_notice
    sent(at)
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_agent_fork.py", line 240, in sent
    raise AssertionError((rendered[:3], rendered[-4:], statuses)) from None
AssertionError: (['input c569678d / Sodashitsu tab 55933ee5', '> c569678d active', '                                                                                '], ['                                                                                ', '                                                                                ', '────────────────                                                                ', '❯                                                                               '], ['checkout_created', 'detected', 'awaiting_input', 'awaiting_input', 'detected', 'ready', 'sent'])
```

通知監視より先にクリップボードを止める順序に戻すと、補助処理の終了待ちに入った時点で開始接続が残り、次のテストが失敗した。ソースを復元し `cmp` で一致を確認した。

```text
clipboard cancellation observed a live start connection
test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 98 filtered out; finished in 0.00s
```

固定候補 `ebfc93f5` のRustテスト99件と登録スモーク8本が通った。通常操作の7本に加えて、閉じたのが表示用の接続だけであること、再接続後は別の接続で子ペインの表示ACKが届くこと、開始済みの通知を再照会せず表示することを確認した。

```text
test result: ok. 99 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 2.41s
ok TUI first notice: receipt survives a display disconnect before the result can be drawn
smoke: pass (exit 0, 8 本)
```
