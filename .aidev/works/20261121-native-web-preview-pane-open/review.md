# 独立点検 · ペイン内CLIのWebプレビュー起動

## 要件

R1 should 4。省略時に選択する候補と表示許可の集合、完全ID・先頭部分・曖昧の違い、同じ受理結果のIDと終了コード、受理前の取消と受理後の応答喪失、各停止試験を起こす観測点を明記した。

R2 should 1。既に作られたiframe・上流の回収を個別に確かめ、まだ始まっていない経路を起動しない条件を明記した。

## 設計

R1 should 4。受付、受理、物理書出し、CLIの各期限と等号、ロック順序と閉鎖競合、最初の書込みを境にした結果、CLIの表示先とVueの選択が別であることを明記した。

R2 should 1。成功返信の部分書込み後に失効した場合の接続終了と `outcome_unknown` を明記した。

## 構造設計

R1 should 3。Bを選択したAの機器WSと実SSHが要求・返答を運ぶ経路、受付から終了までの専用枠、各試験に固有の依頼IDと未送出・部分送出の違いを記載した。

構造設計R2の残指摘は0件。

## タスク

R1 should 3。期待UUIDと読取りの拒否三条件、起動ゼロバイトと部分送出の結果・追送なし、ブラウザーのアプリ失敗・別iframe、および受理後の上流継続の観測を追記した。

タスクR2の残指摘は0件。

## タスク点検ログ

- T1 R1の残指摘は0件。ペイン封筒の新しいメソッド、閉じた候補と受理の本文、pane/runの相関の2件と、CLIとサーバーのビルド検査が通過した。

- T2 R1 must。元ペインの閉鎖で失効し、管理応答をまだキューに入れていないと確定した場合は、該当RPCだけを `preview_changed` として閉じる。同じヘルパーWSの受理済み依頼が継続することを確認した。
- T2 R1 should。受理待ちの失敗確定前に、古い期限の証明で失敗した時点の受理通知を確かめる。物理返信は受理済みの依頼用の期限で検査する。
- T2 R2 should。受理開始後で通知前の状態と待機側の期限を同じ依頼ゲートで直列化した。実管理WSの受理を有効時刻の確認後に保留し、期限を越えても先に確定した受理が失われないことを確認する。
- T3 R1 must。CLIの各物理書込みと受信完了、サーバーの明示拒否の物理書込みで絶対期限を検査する。[conv:-]
- T3 R1 should。有効な `preview open` のペイン資格不足を終了1とし、構文の誤りを終了2とする。[conv:-]
- T3 R2 should。同時に読書きできるUnix接続に対し、期限の等号でCLIの要求・成功判定とサーバーの明示拒否を止める試験を追加した。[conv:regression-negative-control]
- T3 R2 should。実Unix接続16件を予約し、17件目の拒否、通常の一覧、切断後の再利用を同じサーバーで確認した。[conv:-]

以下は、依頼ゲートと未送出時の拒否分岐を外した際の負対照。

```text
running 3 tests
test runtime::panes::hub::topology::tests::reports::preview_offers_ws::pane_preview_open_cancelled_before_helper_queue_keeps_its_other_view_live ... FAILED
test runtime::panes::hub::topology::tests::reports::preview_offers_ws::pane_preview_open_transfers_ownership_only_after_the_matching_navigation ... FAILED
test runtime::panes::hub::topology::tests::reports::preview_offers_ws::pane_preview_open_timeout_waits_for_an_admitted_acceptance ... FAILED

failures:

---- runtime::panes::hub::topology::tests::reports::preview_offers_ws::pane_preview_open_cancelled_before_helper_queue_keeps_its_other_view_live stdout ----

thread 'runtime::panes::hub::topology::tests::reports::preview_offers_ws::pane_preview_open_cancelled_before_helper_queue_keeps_its_other_view_live' (401461) panicked at crates/server/src/runtime/panes/tests/pane_question_ws.rs:49:14:
called `Result::unwrap()` on an `Err` value: Protocol(ResetWithoutClosingHandshake)
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace

---- runtime::panes::hub::topology::tests::reports::preview_offers_ws::pane_preview_open_transfers_ownership_only_after_the_matching_navigation stdout ----

thread 'runtime::panes::hub::topology::tests::reports::preview_offers_ws::pane_preview_open_transfers_ownership_only_after_the_matching_navigation' (401463) panicked at crates/server/src/runtime/panes/tests/preview_offers_ws.rs:635:35:
preview_changed

---- runtime::panes::hub::topology::tests::reports::preview_offers_ws::pane_preview_open_timeout_waits_for_an_admitted_acceptance stdout ----

thread 'runtime::panes::hub::topology::tests::reports::preview_offers_ws::pane_preview_open_timeout_waits_for_an_admitted_acceptance' (401462) panicked at crates/server/src/runtime/panes/tests/preview_offers_ws.rs:621:9:
the deadline beat an already admitted acceptance


failures:
    runtime::panes::hub::topology::tests::reports::preview_offers_ws::pane_preview_open_cancelled_before_helper_queue_keeps_its_other_view_live
    runtime::panes::hub::topology::tests::reports::preview_offers_ws::pane_preview_open_timeout_waits_for_an_admitted_acceptance
    runtime::panes::hub::topology::tests::reports::preview_offers_ws::pane_preview_open_transfers_ownership_only_after_the_matching_navigation

test result: FAILED. 0 passed; 3 failed; 0 ignored; 0 measured; 1078 filtered out; finished in 0.59s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

T2の該当箇所の独立再点検は残指摘0件。

サーバーのプレビュー試験65件が通過した。実OpenSSH用の別プロセスfixtureはこの単体実行では1件除外された。

T3の該当箇所の独立再点検は残指摘0件。サーバー68件が通過した。期限時の非ブロッキング書込み、受信完了、拒否応答の検査を一つずつ外した負対照を以下に記す。元のファイルへの復元は `cmp` で確認した。

CLIの書込み

```text
running 1 test

thread 'pane_invocation::linux::tests::ready_unix_sockets_cannot_send_or_complete_at_the_exact_deadline' (432261) panicked at crates/sodactl/src/pane_invocation.rs:383:13:
request was sent at the deadline
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
test pane_invocation::linux::tests::ready_unix_sockets_cannot_send_or_complete_at_the_exact_deadline ... FAILED

failures:

failures:
    pane_invocation::linux::tests::ready_unix_sockets_cannot_send_or_complete_at_the_exact_deadline

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 92 filtered out; finished in 0.00s

error: test failed, to rerun pass `-p sodactl --bin sodactl`
```

CLIの受信

```text
running 1 test

thread 'pane_invocation::linux::tests::ready_unix_sockets_cannot_send_or_complete_at_the_exact_deadline' (432503) panicked at crates/sodactl/src/pane_invocation.rs:388:29:
called `Result::unwrap_err()` on an `Ok` value: [99, 111, 109, 112, 108, 101, 116, 101, 32, 114, 101, 112, 108, 121, 10]
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
test pane_invocation::linux::tests::ready_unix_sockets_cannot_send_or_complete_at_the_exact_deadline ... FAILED

failures:

failures:
    pane_invocation::linux::tests::ready_unix_sockets_cannot_send_or_complete_at_the_exact_deadline

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 92 filtered out; finished in 0.00s

error: test failed, to rerun pass `-p sodactl --bin sodactl`
```

サーバーの拒否応答

```text
running 1 test

thread 'runtime::pane_invocation::preview::tests::a_writable_unix_socket_does_not_publish_a_rejection_at_the_deadline' (435084) panicked at crates/server/src/runtime/pane_invocation/preview.rs:249:9:
rejection was published at the deadline
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
test runtime::pane_invocation::preview::tests::a_writable_unix_socket_does_not_publish_a_rejection_at_the_deadline ... FAILED

failures:

failures:
    runtime::pane_invocation::preview::tests::a_writable_unix_socket_does_not_publish_a_rejection_at_the_deadline

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 1083 filtered out; finished in 0.00s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

## 横断点検

- R1 must。固定の管理WSの送信待ちに入った後でも、物理送信直前の表示状態を検査する。非表示で未送信と確定した場合は同じ表示を待機させ、既に送信した場合は同じ依頼の受理結果を使う。[conv:regression-negative-control]
- R1 should。実PTYで完全UUID、先頭部分、省略、停止した唯一の候補、候補なし、表示許可なし、未接続の表示許可、複数件と他ペインを確認した。拒否ではブラウザーの表示一覧と上流に依頼が出ない。[conv:-]
- R1 should。CLI終了、候補差替え、Bの物理SSH切断を別々に行い、保留中の各上流ソケットのEOFとiframeの撤去を同じ依頼で確認する。[conv:-]

R2の残指摘は0件。

管理WSの物理送出直前のコールバックだけを外した試験では、送信待ちだった受理が非表示への切替後に送られた。元のファイルへの復元は `cmp` で確認した。

```text
RUN  v5.0.1 /workspaces/sodashiitsu-rust/web

 ❯ tests/client.test.ts (93 tests | 1 failed | 92 skipped) 27ms
   ❯ current preview application and navigation (13)
     × defers a queued preview accept when hidden and preserves an already sent reply 25ms

⎯⎯⎯⎯⎯⎯⎯ Failed Tests 1 ⎯⎯⎯⎯⎯⎯⎯

 FAIL  tests/client.test.ts > current preview application and navigation > defers a queued preview accept when hidden and preserves an already sent reply
AssertionError: expected { id: 2, …(2) } to be undefined

- Expected:
undefined

+ Received:
{
  "id": 2,
  "method": "preview_view_accept",
  "params": {
    "request_id": "33333333-3333-4333-8333-333333333333",
    "viewer_id": "11111111-1111-4111-8111-111111111111",
  },
}

 ❯ tests/client.test.ts:975:19
    973|     const early = socket.sent.find(request => request.method === 'prev…
    974|     if (early) socket.reply(early.id, { request_id: view.request_id, s…
    975|     expect(early).toBeUndefined();
       |                   ^
    976|     await expect(queued).resolves.toBe(false);
    977|

⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯[1/1]⎯


 Test Files  1 failed (1)
      Tests  1 failed | 92 skipped (93)
   Start at  07:25:20
   Duration  548ms (transform 83%, import 11%, tests 6%, worker 1%)
```

## 同じ表示先の複数依頼の点検

- T5 R1 must。ヘルパーのまとめ応答と表示を一件閉じる操作が重なる場合も確かめる。現行コードには一覧専用の `Subject::PreviewActive` があり、キュー投入前の失効を `preview_changed` として同じWSに返す。Bの実OpenSSHとChromiumで返信をキュー投入前に保留し、一件だけを閉じた後にそのエラーと次の正しい一覧を同じチャネルで観測する試験を追加した。物理送出後に結果が不明な場合の失効は、手動ヘルパーの設計どおり接続を閉じる。[conv:regression-negative-control]

T5 R2の残指摘は0件。一覧のキュー投入前は現行の失効応答が使われることを差分の再点検で確認した。

## 最終レビュー R1

```text
CHECK: findings
FINDINGS: 2
- [must] 受理済みの表示を1件閉じたとき、その表示のアプリWS返信がキュー投入前で止まっていると、共有ヘルパーWSまで終了し、別の表示も回収されます。一方の preview_ws_read を BeforeAppSocketData で保留して閉じると確認できます。根拠: ws/preview.rs:542–571, preparations/transfer.rs:38–45 [conv:regression-negative-control]
- [must] 保留中の表示のブラウザー取消と元CLIの終了が重なると、元ペインの確認と閉鎖の間に Changed が返り、ブラウザーが共有管理WSを閉じます。根拠: panes/hub.rs:851–855, preparations/offers_state.rs:77–83, web/src/client.ts:976–984 [conv:regression-negative-control]
```

## T6の点検

- R1 should。実Unixソケットで予約した接続を切り、サーバーのEOFによる同じゲートの閉鎖を確認してから、保留したCloseの判断を再開する試験に変えた。[conv:regression-negative-control]
- R1 should。実SSH上の止めたアプリ返信について、同じヘルパーのチャネル、RPC ID、stream IDを観測する。結果は `preview_changed` だけで、旧本文は送られないことを照合する。[conv:e2e-observe-browser]

二つの対象RPCに対する新しい拒否処理だけを外した負対照。元のファイルとの一致を `cmp` で確認した。

```text
failures:

---- runtime::panes::hub::topology::tests::reports::preview_app_socket_ws::preview_app_socket_ws_fences_full_control_messages_and_pending_private_data stdout ----

thread 'runtime::panes::hub::topology::tests::reports::preview_app_socket_ws::preview_app_socket_ws_fences_full_control_messages_and_pending_private_data' (561052) panicked at crates/server/src/runtime/panes/tests/pane_question_ws.rs:49:14:
called `Result::unwrap()` on an `Err` value: Protocol(ResetWithoutClosingHandshake)
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace

---- runtime::panes::hub::topology::tests::reports::preview_offers_ws::pane_preview_close_overlapping_caller_exit_keeps_the_same_viewer_and_helper stdout ----

thread 'runtime::panes::hub::topology::tests::reports::preview_offers_ws::pane_preview_close_overlapping_caller_exit_keeps_the_same_viewer_and_helper' (561183) panicked at crates/server/src/runtime/panes/tests/preview_offers_ws.rs:1038:5:
assertion `left == right` failed
  left: Object {"code": String("preview_changed")}
 right: Object {"code": String("preview_not_found")}


failures:
    runtime::panes::hub::topology::tests::reports::preview_app_socket_ws::preview_app_socket_ws_fences_full_control_messages_and_pending_private_data
    runtime::panes::hub::topology::tests::reports::preview_offers_ws::pane_preview_close_overlapping_caller_exit_keeps_the_same_viewer_and_helper

test result: FAILED. 67 passed; 2 failed; 1 ignored; 0 measured; 1015 filtered out; finished in 5.72s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

T6 R2の残指摘は0件。

## 最終レビュー R2

CHECK: ok
FINDINGS: 0

独立レビュアーが二件の修正、実UnixのEOF、同じBヘルパーチャネルで旧本文のない拒否と残ったアプリWSを照合した。別worktreeの配布候補 `e4de3b6f` は7コマンドを通過し、二つの拒否を外した負対照は意図した箇所で失敗した。キュー投入後の結果不明では管理接続を終了する。
