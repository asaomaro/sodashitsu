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
