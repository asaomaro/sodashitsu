# 検証 · ローカル承認待ちの配送

製品コミット `0a7ee50a1cb7a6edbab8b5a8a525ed685722188f` を隔離作業ツリーからビルドしてWSL2上のLinuxで検証した。承認画面と受信記録には隔離したCodexの端末フィクスチャを使い、実PTYと通常の管理WebSocketを通した。文面と発火の参照は固定TypeScript `176b20258b2082fa92b70abebc07e08e3023caef`。

## 受入基準

- AC1。番号が採用された承認待ちに1秒の期限を設定し、承認が先に解けたときは出力も履歴も空だった。通常管理WSで確定した承認待ちトリガと通知モードは、次のラウンドで送信キーを1回受け取った。新規観測の現在値、同じ番号、明示再開時に続いていた承認、サーバー再起動後の最初の承認画面では配送を作らなかった。
- AC2。作業中の配送先には待機を記録し、解消後に先が空いた際は見送りを履歴に追加した。永続化の途中で元を解消した試験では、実画面に変更の印を見てから保存を進め、書込みなし・使用枠返却を確認した。本文後の解消と元runの交代では本文だけが残り、Enterはなく、部分の履歴が1件あり、枠を保持した。受信済みでも確認結果が失われた場合は結果不明を1件だけ残し、枠を保持した。同じ承認画面の改訂でも古い本文を止めた。PTYの部品試験はカーネル未読・読取りロック競合・改訂変更と停止を実PTYで確認した。
- AC3。管理WSから確定した承認待ちトリガではテンプレートの本文を実バイトで確認した。通知モードでは固定の案内、完全な元のID、現在の承認画面の指定行、利用者が返答する旨を実バイトから確認した。Domain試験が現在の表示名・制御と改行の整形・Unicode・本文の上限・保存した枠の読取り・種別の確認を扱った。どちらの送信も通常の管理WSの履歴に現れた。
- AC4。受け手の実PTYが読んだブラケット付きペーストとEnterを比較した。元の承認が続く間の重複、現在の担当・実行・先の作業、起動時と明示再開の基準を確認した。既存の完了線、手動入力と旧送信キーの順序、通知と独立した通常の予約入力も固定製品コミットで通過した。

## 独立起動確認

外部作業ツリーの `aidev smoke` が終了0。合計324件が通過した（同一テストの重複を除く）。サーバーはGraph45件、PTY所有者40件、通常予約の入力1件の和集合70件。PTY51件（`process`あり）、観測59件、Domain85件（doc-test 2件を含む）、端末59件。通常WSを開いたサーバーの起動・認証、実PTYの処理、サーバーの再起動を含む。全ランナーで失敗・ignoreは0件。

## 負の対照

外部作業ツリーの候補を固定したまま、個別に元の出力改訂、承認保持の起床期限、カーネル未読の確認を抑止した。それぞれ、旧本文が送信済みになる、起床時刻がずれる、未読出力があっても資格が返る箇所でテストが失敗した（各終了101）。3ファイルを元に戻し、ファイルごとの一致と製品差分のないことを確かめた。

```text
$ cargo test --locked -p sodashitsu-server --lib runtime::agents::tests::owner_tests::graph_approval_repaint_in_the_same_round_refunds_an_unwritten_body -- --exact
   Compiling sodashitsu-pty v0.1.0 (/tmp/soda-graph-approval-acceptance.5uMfLrsR/tree/crates/pty)
   Compiling sodashitsu-tui v0.1.0 (/tmp/soda-graph-approval-acceptance.5uMfLrsR/tree/crates/tui)
   Compiling sodashitsu-agent-observation v0.1.0 (/tmp/soda-graph-approval-acceptance.5uMfLrsR/tree/crates/agent-observation)
   Compiling sodashitsu-server v0.1.0 (/tmp/soda-graph-approval-acceptance.5uMfLrsR/tree/crates/server)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 1m 48s
     Running unittests src/lib.rs (/workspaces/sodashiitsu-rust/target/debug/build/sodashitsu-server/b3d108487ef63a50/out/sodashitsu_server-b3d108487ef63a50)

running 1 test
test runtime::agents::tests::owner_tests::graph_approval_repaint_in_the_same_round_refunds_an_unwritten_body ... FAILED

failures:

---- runtime::agents::tests::owner_tests::graph_approval_repaint_in_the_same_round_refunds_an_unwritten_body stdout ----

thread 'runtime::agents::tests::owner_tests::graph_approval_repaint_in_the_same_round_refunds_an_unwritten_body' (3512349) panicked at crates/server/src/runtime/agents/tests/owner_tests.rs:1298:5:
assertion `left == right` failed
  left: String("sent")
 right: "failed"
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    runtime::agents::tests::owner_tests::graph_approval_repaint_in_the_same_round_refunds_an_unwritten_body

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 1261 filtered out; finished in 5.90s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
Negative control exit: 101

$ cargo test --locked -p sodashitsu-server --lib runtime::panes::graph_delivery::tests::graph_approval_deadline_and_ready_state_follow_the_current_round -- --exact
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.20s
     Running unittests src/lib.rs (/workspaces/sodashiitsu-rust/target/debug/build/sodashitsu-server/b3d108487ef63a50/out/sodashitsu_server-b3d108487ef63a50)

running 1 test
test runtime::panes::graph_delivery::tests::graph_approval_deadline_and_ready_state_follow_the_current_round ... FAILED

failures:

---- runtime::panes::graph_delivery::tests::graph_approval_deadline_and_ready_state_follow_the_current_round stdout ----

thread 'runtime::panes::graph_delivery::tests::graph_approval_deadline_and_ready_state_follow_the_current_round' (3512542) panicked at crates/server/src/runtime/panes/graph_delivery.rs:559:13:
assertion `left == right` failed
  left: Some(Instant { tv_sec: 840533, tv_nsec: 112972534 })
 right: Some(Instant { tv_sec: 840530, tv_nsec: 123972534 })
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    runtime::panes::graph_delivery::tests::graph_approval_deadline_and_ready_state_follow_the_current_round

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 1261 filtered out; finished in 0.00s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
Negative control exit: 101

$ cargo test --locked -p sodashitsu-pty --features process linux::tests::output_stamp_rejects_contention_unread_kernel_output_and_stale_consumed_output -- --exact
   Compiling sodashitsu-pty v0.1.0 (/tmp/soda-graph-approval-acceptance.5uMfLrsR/tree/crates/pty)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 1.91s
     Running unittests src/lib.rs (/workspaces/sodashiitsu-rust/target/debug/build/sodashitsu-pty/7ed6b940c7f15140/out/sodashitsu_pty-7ed6b940c7f15140)

running 1 test
test linux::tests::output_stamp_rejects_contention_unread_kernel_output_and_stale_consumed_output ... FAILED

failures:

---- linux::tests::output_stamp_rejects_contention_unread_kernel_output_and_stale_consumed_output stdout ----

thread 'linux::tests::output_stamp_rejects_contention_unread_kernel_output_and_stale_consumed_output' (3512693) panicked at crates/pty/src/linux/mod.rs:493:42:
unread output
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    linux::tests::output_stamp_rejects_contention_unread_kernel_output_and_stale_consumed_output

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 44 filtered out; finished in 0.01s

error: test failed, to rerun pass `-p sodashitsu-pty --lib`
Negative control exit: 101
```

## 実装中に見つかった失敗

通知線の使用枠を保存したあとに読み戻すと、旧来の検証がその値を拒否した。通知モードに対する永続枠を検証に追加し、同じテストが通過した。テスト用の入力に必須フィールドを加え、所有権を受け取る再起動フィクスチャも修正した。初期のビルド容量不足からは、完了済み・中断済みの検証生成物を整理して復旧した。ビルドログを証跡に含めた。

```text
$ cargo test --locked -p sodashitsu-domain graph_links
---- graph_links::tests::approval_reservations_require_the_current_supported_delivery_kind stdout ----

thread 'graph_links::tests::approval_reservations_require_the_current_supported_delivery_kind' (3463550) panicked at crates/domain/src/graph_links/tests.rs:540:9:
assertion `left == right` failed
  left: Err(Invalid)
 right: Ok(Document { schema_version: 1, revision: 1, paused: false, links: [Link { id: 9c7d8cbb-8f4c-405c-8dc7-ccdfbf3d3bd4, from: 00000000-0000-0000-0000-000000000001, to: 00000000-0000-0000-0000-000000000002, rule: Trigger { on: Blocked, prompt: "check {output}", output_lines: Some(1), when_busy: Wait }, limit: 10, paused: false, usage: Usage { used: 0, last_slot: None, epoch: 0 } }, Link { id: b921b3eb-6c9a-4875-807b-2d408a01d33b, from: 00000000-0000-0000-0000-000000000001, to: 00000000-0000-0000-0000-000000000003, rule: Approval { mode: Notify, output_lines: 3 }, limit: 10, paused: false, usage: Usage { used: 1, last_slot: Some(d2013e70-2087-48e4-ad9b-7671d91cd839), epoch: 0 } }, Link { id: f901147f-d005-4c76-9a54-9ddc885d5748, from: 00000000-0000-0000-0000-000000000002, to: 00000000-0000-0000-0000-000000000003, rule: Approval { mode: Delegate, output_lines: 2 }, limit: 10, paused: false, usage: Usage { used: 0, last_slot: None, epoch: 0 } }] })
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    graph_links::tests::approval_reservations_require_the_current_supported_delivery_kind

test result: FAILED. 41 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out; finished in 1.00s

error: test failed, to rerun pass `-p sodashitsu-domain --lib`
```

[生ログ、外部起動の手順、検証用の差分](evidence/approval-delivery-validation.tar.gz)

## 検証範囲

Linuxのローカル線と現行のClaude Code・Codexの物理入力経路。承認待ちの実端末の組み合わせ試験は隔離Codexで行った。実モデル、別機器、承認の返答代理、監督役への配下案内と他OSは後続。元PTYが新しい出力を生成したかは、各物理書込みの直前に元の出力ロック下で改訂・カーネル未読を確認した時点で判定する。
