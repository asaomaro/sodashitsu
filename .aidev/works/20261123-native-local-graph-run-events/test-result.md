# 検証 · ローカルの連携結果を現在の管理接続へ配信

固定製品コミット `3d0832131533c48132dfc9f60f84dd51316661af` を隔離した作業ツリーから起動した。通常管理のTCP WebSocketと隔離Linux PTYを使った。固定TypeScript `176b20258b2082fa92b70abebc07e08e3023caef` の結果通知を参照した。

- AC1。通常管理接続で登録と解除を実行した。実PTYで完了の本文とEnterを読み、二つの接続が同じ採用順と結果を受け、既存履歴も同じ線・時刻・結果・本文を返した。別の試験で実PTYの承認待ちが配送先の作業中に保留され、元の画面が戻ったあと両接続に同じ見送りの理由が届いた。未購読の接続では受信しなかった。履歴に保持した実体と配信が同じ行を使うことも部品試験で照合した。
- AC2。登録の応答を書けないうちに結果を記録した。健全な別の接続では先に結果を受け、保留を解除した登録元では最初に登録の応答、その後に同じ結果を受けた。遅い登録先だけにリングの欠落を一回通知し、同じ間に別の接続が65件を採用順に受信して通常のPTY入力も受理された。再購読で新しい結果が届き、過去50件は既存の履歴で読めた。
- AC3。同じ接続での解除と再購読、別接続の新しい購読ID、相手の購読IDによる解除の拒否、無効な入力、通常管理と橋渡しの資格境界を確認した。同期送信の直前で保留し、線を削除または接続を取り消したあとに結果が届かないことを観測した。削除した線の履歴も消えた。接続だけを失効させた場合は、新しい接続は過去の結果を履歴から読めた。
- AC4。実PTYと通常管理接続の4ケース、共通のGraph、所有者、通常予約入力と通知の回帰を実行した。現行の履歴の順番、同じ時刻と逆行した時刻、履歴の上限、設定の保存中の通常入力を合わせて確認した。

## 独立起動確認

固定の外部作業ツリーで `aidev smoke` は終了0。Graph51件、所有者40件、通常の予約入力1件の和集合76件が通過した。通知だけを選ぶ最初の細かいフィルターは0件だったため、同じ固定作業ツリーで `--lib notification -- --test-threads 4` も実行した。通知・機器・橋渡しの18件が通った。合計94件。失敗・ignoreは0件。

## 負の対照

固定製品の外部作業ツリーで、現在の線のゲートを省くと削除済みの線の結果が届いた。欠落後も受信口を残すと旧購読に蓄積していた結果が届いた。該当の観測試験が両方とも終了101で失敗した。二つの改変を元に戻し、ファイルの一致と固定コミットに対して製品差分がないことを確認した。

```text
$ cargo test --locked -p sodashitsu-server --lib runtime::ws::graph::tests::graph_result_watch_discards_a_held_result_after_a_line_is_deleted_or_connection_is_revoked -- --exact
   Compiling sodashitsu-server v0.1.0 (/tmp/soda-graph-run-events/tree/crates/server)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 1m 46s
     Running unittests src/lib.rs (/workspaces/sodashiitsu-rust/target/debug/build/sodashitsu-server/b3d108487ef63a50/out/sodashitsu_server-b3d108487ef63a50)

running 1 test
test runtime::ws::graph::tests::graph_result_watch_discards_a_held_result_after_a_line_is_deleted_or_connection_is_revoked ... FAILED

failures:

---- runtime::ws::graph::tests::graph_result_watch_discards_a_held_result_after_a_line_is_deleted_or_connection_is_revoked stdout ----

thread 'runtime::ws::graph::tests::graph_result_watch_discards_a_held_result_after_a_line_is_deleted_or_connection_is_revoked' (3584257) panicked at crates/server/src/runtime/ws/graph/tests.rs:1319:5:
unexpected graph result
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    runtime::ws::graph::tests::graph_result_watch_discards_a_held_result_after_a_line_is_deleted_or_connection_is_revoked

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 1267 filtered out; finished in 0.05s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
Negative control exit: 101

$ cargo test --locked -p sodashitsu-server --lib runtime::ws::graph::tests::graph_result_watch_slow_subscriber_gets_one_gap_while_healthy_input_and_delivery_continue -- --exact
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.15s
     Running unittests src/lib.rs (/workspaces/sodashiitsu-rust/target/debug/build/sodashitsu-server/b3d108487ef63a50/out/sodashitsu_server-b3d108487ef63a50)

running 1 test
test runtime::ws::graph::tests::graph_result_watch_slow_subscriber_gets_one_gap_while_healthy_input_and_delivery_continue ... FAILED

failures:

---- runtime::ws::graph::tests::graph_result_watch_slow_subscriber_gets_one_gap_while_healthy_input_and_delivery_continue stdout ----

thread 'runtime::ws::graph::tests::graph_result_watch_slow_subscriber_gets_one_gap_while_healthy_input_and_delivery_continue' (3584282) panicked at crates/server/src/runtime/ws/graph/tests.rs:1319:5:
unexpected graph result
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    runtime::ws::graph::tests::graph_result_watch_slow_subscriber_gets_one_gap_while_healthy_input_and_delivery_continue

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 1267 filtered out; finished in 0.07s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
Negative control exit: 101
```

## 実装中に見つかった失敗

実装中の最初のGraph検証で、既存の設定保存中のACKと端末入力を観測する試験がJSON読取りで止まった。同じ実行物で該当試験を単独で再実行し、次いでGraph全体の47件が通過した。新規の試験は重複購読の応答に既存の `capacity` を期待するよう修正した。集約の試験では元の観測が一時的に取得できないと `source_changed` が届く回があり、元の実画面が戻ったことを確認した上で、現在の履歴に記録した理由と両方の配信内容を照合するようにした。同じ実行の既存の所有者試験で `resolved` が記録される経路を維持している。

[生ログ、外部起動の手順、検証用の差分](evidence/live-graph-results-validation.tar.gz)

## 検証範囲

今回の提供範囲はLinuxの通常管理WSでのローカル配送結果。受信と履歴の実端末検証には隔離Codexの端末フィクスチャを使った。Vueでの強調と表示、別機器の結果は後続。
