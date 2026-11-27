# テスト結果 · Linuxローカルの予約をWeb・端末版から運用する

## T1 · 予約API・更新通知・日時

- Webの対象テスト3件と型検査が通過した。現行DTO、現地日時と夏時間、未編集時のミリ秒、古い一覧の破棄と再読込、二重送信、接続切替時の受付結果不明、不正な応答を拒否として確定しないことを確認した。
- TUIの対象Rustテスト3件が通過した。明示UTCオフセット、夏時間の重複・欠落、日時の範囲、元ミリ秒、接続内の改訂下限と新接続での更新、正当な拒否と結果不明を照合した。Rust書式検査と差分検査も通過した。
- 既存のREST・WS契約を利用する。配布Vue・端末版と実サーバーを使った画面・接続の結合検証はT2〜T4で行う。

## T2 · 配布Vueの予約操作

- Vue型検査、WebビルドとRust配布ビルドが通過した。配布Vueの実Chromium 2件を確認した。狭い画面で登録・編集・無効化・手動実行・削除・履歴・通常入力への復帰を操作し、実シェルの出力と終了コードを実行IDと照合した。
- 保存のHTTP要求をサーバーが受理した後、応答を保持してWebSocketを切断した。画面に受付結果不明が出て、再接続後に保存済みの予約を確認できた。物理POSTは1回だった。
- 既存のPlaywright設定は対象specを個別に列挙しており、初回は `No tests found` だった。対象specを指定した一時設定で配布候補を検証した。登録設定への結線はT4で行う。

## T3 · Linux端末版の予約操作

- 確定したT1・T2と端末版の差分で、TUI lib 108件と配布ビルドが通過した。外側TTYで正しい入力先の描画を待ってから、予約の作成、複数行貼り付け、実行、履歴、Escでのシェル復帰と通常入力を確認した。
- 描画のたびに入力デコーダーが初期化され、予約画面の描画直後のキーを破棄し得た。入場時の入力境界を保ち、同じ予約画面内の更新では入力を維持するようにした。試験は固定待機を使わず、実際の入力先と描画の準備を観測した。
- 古い保存応答や別の操作で編集中の下書きを閉じないことと、本文にカーソルと同じ記号を含む場合もセル幅とカーソル位置に沿って表示することを回帰テストで確認した。

## T4 · 予約の配布検証

- 通常のPlaywright設定で実Chromium 3件が通過した。予約を実行した後に定義を編集・削除し、通常再起動しても、同じ実行ID・開始時の名前と本文・出力・成功を確認できた。保存受理後の切断と、実行が完了した後に受付応答が届かず切断した場合には、画面に受付結果不明が出た。再接続して古い応答を解放しても実行履歴1件、実POST1件だった。
- 外側TTYと実シェルで、予約一覧から登録・複数行貼り付け・手動実行を行い、実行IDを照合した。編集・削除と通常再起動を経ても古い定義と出力を同じIDで表示した。閉じて元のシェルへ戻ると通常入力が届いた。最初の試験は外側PTYの初期化と幅指定が競合し、実行IDが表示幅で切れて失敗した。入力先・可視カーソルを観測した後に幅を確定して通過した。
- 隔離した既存サーバー受け入れ試験2本が通過した。実シェルの作業場所・環境、失敗・終了コード・出力、削除済みの履歴、一回と定期、停止と再起動後の中断を確認した。実PTYとCodex名の試験プロセスからの実フックでは、本文送信途中の `unknown`、同じIDでの `interrupted`、再送なし、後続の本文とEnter各1回を確認した。失敗・中断・送信不明の内部発生と履歴はこの共通バックエンドの検証で確認し、画面操作の受付結果不明は上記の別試験で観測した。
- Webの既存単体と追加ケースを合わせた4件が通過した。同一世代の必要改訂未達と古い文書を処理し、旧HTTPと旧WebSocketの到着後も接続を切り替えた画面への反映を拒んだ。新しい接続は、旧接続より低い正当な改訂から再開した。
- 隔離した実ブラウザ試験で、受付応答を保留して実行枠が空き、接続を開き直した後に同じ手動実行要求を意図的にもう1回送った。2回目も実サーバーから `202` を受け、同じ物理POST回数の検査が失敗した。この対照は試験側で再送を作ったもので、配布本体を変更していない。

```text
    Expected: 1
    Received: 2

      250 |     }, jobId);
      251 |     expect(replay).toBe(202);
    > 252 |     expect(runPosts).toBe(1);
          |                      ^
```

- 実Chromiumの二つの画面で独立のWebSocketを使い、片方の登録・編集・削除がもう片方へ手動更新なしで届いた。購読と改訂通知を観測した。
- Web本体の再送抑止を検証するため、隔離したクライアント本体に「受付結果不明の手動実行を新しい物理接続で自動再送する」処理だけを挿入した。ClientとController、擬似HTTP・WS、偽タイマーを使う同じ試験で、製品の通常版は1回、対照版は2回となった。
- 端末版は別の隔離候補で、編集世代の確認と、本文のカーソル位置を追跡する処理をそれぞれ以前の判定に戻した。古い保存による編集中の破棄と、本文の記号をカーソルと取り違えるケースの回帰テストがそれぞれ失敗した。初稿の実TTY試験は入力後の画面更新を待つ段階で失敗した。同期の調整も行っており、デコーダーの初期化だけが原因かは独立試験で確認していない。

### 隔離した変更の生出力

再送

```text
AssertionError: expected 2 to be 1 // Object.is equality

- Expected
+ Received

- 1
+ 2

 ❯ web/tests/schedules.test.ts:152:19
    150|     release(Response.json({ id: C, revision: 1 }, { status: 202 }));
    151|     await vi.advanceTimersByTimeAsync(100);
    152|     expect(sends).toBe(1);
       |                   ^
    153|   } finally {
    154|     current?.dispose();

⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯[1/1]⎯


 Test Files  1 failed (1)
      Tests  1 failed | 4 skipped (5)
   Start at  02:36:11
   Duration  515ms (transform 83%, import 10%, tests 7%, worker 1%)
```

編集世代

```text
---- view::tab::schedule::tests::delayed_save_and_other_operations_do_not_close_a_new_draft stdout ----

thread 'view::tab::schedule::tests::delayed_save_and_other_operations_do_not_close_a_new_draft' (1109293) panicked at crates/tui/src/view/tab/schedule.rs:573:9:
assertion failed: view.save_generation().is_some()
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    view::tab::schedule::tests::delayed_save_and_other_operations_do_not_close_a_new_draft

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 107 filtered out; finished in 0.00s

error: test failed, to rerun pass `-p sodashitsu-tui --lib`
```

カーソル位置

```text
---- view::tab::schedule::tests::multiline_body_wraps_and_keeps_the_cursor_line_visible stdout ----

thread 'view::tab::schedule::tests::multiline_body_wraps_and_keeps_the_cursor_line_visible' (1109966) panicked at crates/tui/src/view/tab/schedule.rs:605:9:
"\u{1b}[0m\u{1b}[2J\u{1b}[1;1HSchedules\u{1b}[2;1H(missing t\u{1b}[3;1Harget)\u{1b}[4;1H> Body: │o\u{1b}[5;1Hne"
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    view::tab::schedule::tests::multiline_body_wraps_and_keeps_the_cursor_line_visible

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 107 filtered out; finished in 0.00s

error: test failed, to rerun pass `-p sodashitsu-tui --lib`
```

## 確定候補 `028a802d` の判定

- 固定コミットの隔離worktreeから配布用バイナリを使ったaidev smoke 4本が通過した。実TTY、予約サーバーの実シェル、実PTYのフックと復旧、実Chromium 3件を確認した。
- Chromiumは同じ製品の既存の依存を参照した。pnpmの依存確認では隔離worktreeのシンボリックリンクに警告が出た。テストは3件とも通過した。
- 要件・設計・タスクの対応は `aidev coverage --strict` の9/9件が通過した。

## 最終レビュー後の端末版の時刻

- 端末版の履歴に、開始と終了・中断・送信結果の確定時刻を別行で表示した。終了コード、状態、出力も区別した。修正版のTUI対象5件、配布ビルド、実TTYが通過した。実行時のAPIのUTCミリ秒から求めた二つの時刻が、編集・削除・通常再起動の後も同じ実行IDの画面に出ることを確認した。
- 修正前の配布バイナリを隔離して、新しい実TTY試験が終了日時を表示できず失敗することを確認した。

```text
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_schedules.py", line 154, in <module>
    main()
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_schedules.py", line 127, in main
    history(tty, run, label, body, ('T4_RESULT_ONE', 'T4_RESULT_TWO'))
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_schedules.py", line 76, in history
    tty.until(marker, at, timeout=15)
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_viewer.py", line 421, in until
    self.receive(left, marker)
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_viewer.py", line 425, in receive
    assert ready, f"outer PTY did not display {marker!r}"
           ^^^^^
AssertionError: outer PTY did not display b'Finished: 2026-11-27T17:41:46.069Z'
```

- 修正後の確定候補 `06705c5b` の隔離worktreeからaidev smokeを再実行し、実TTY、実シェル、実PTYとフックの復旧、実Chromium 3件の4本がすべて通過した。Chromiumは同一依存のCLIを直接呼び、依存確認のシンボリックリンク警告は出なかった。
