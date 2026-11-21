# 独立点検 · ブラウザーPCのプレビューゲートウェイ

## Requirements

R1 should 5。表示先IDからの所有者の順序、厳密な入口と発行Cookie、期限と保留中の取消、実アプリのヘッダーとデータ、共有回数と別表示の回収を具体化した。

Requirements R2の残指摘は0件。

## Design

R1 must 1・should 4。認可後のHTTPとWSのOrigin、Cookieの属性と等号、既存CSPの扱い、制御操作と共有レート、実アプリの入力と受信結果を明記した。

Design R2の残指摘は0件。

## Architecture

R1 should 4。アップグレード前後の接続枠と終了、消費の確定とCookieの物理送出、待ち行列と遅い開始応答の取消、案件終了の監視間隔を明記した。

Architecture R2の残指摘は0件。

## Tasks

R1 should 4。本文待機とCookie送出を別々に止め、混雑時に送ったRPCの記録を照合し、案件確認で別表示の継続を確かめる。実ブラウザーの認可順序と比較する具体値を明記した。

R2 should 1。無通信と混雑の両方で、撤回成立から11秒の観測を追加した。該当行の独立再点検で残指摘は0件。

## タスク点検ログ

- T1 R1 should。認可の時刻を状態ロックの中で読み、待機後の等号を受付・消費の両方で拒否するよう修正した。
- T1 R1 should。実TCPの認可POSTをHyperの最初の書込みで止め、チケットを消費済みにした後、閉鎖によってCookieが一切届かないことを観測する試験を追加した。
- T1 R2の残指摘は0件。実TCP・制御時計の7試験が成功した。ロック前の時刻取得を復元したとき、および物理送出の権限を外したときは、どちらも対応試験が失敗した。

### T1の負の対照

時刻をロック前に戻した出力。

```text
running 1 test
test web_preview::gateway::access::tests::acceptance_clock_is_read_under_the_lock_before_admission_or_consumption ... FAILED

failures:

---- web_preview::gateway::access::tests::acceptance_clock_is_read_under_the_lock_before_admission_or_consumption stdout ----

thread 'web_preview::gateway::access::tests::acceptance_clock_is_read_under_the_lock_before_admission_or_consumption' (24910) panicked at crates/sodactl/src/web_preview/gateway/access.rs:312:13:
assertion failed: matches!(access.state.try_lock(), Err(std::sync::TryLockError::WouldBlock))
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    web_preview::gateway::access::tests::acceptance_clock_is_read_under_the_lock_before_admission_or_consumption

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 74 filtered out; finished in 0.00s

```

物理送出の権限検査を外した出力。

```text
running 1 test
test web_preview::gateway::tests::closing_after_consume_blocks_the_socket_and_never_restores_the_ticket ... FAILED

failures:

---- web_preview::gateway::tests::closing_after_consume_blocks_the_socket_and_never_restores_the_ticket stdout ----

thread 'web_preview::gateway::tests::closing_after_consume_blocks_the_socket_and_never_restores_the_ticket' (25565) panicked at crates/sodactl/src/web_preview/gateway/tests.rs:340:14:
called `Result::unwrap_err()` on an `Ok` value: ()
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    web_preview::gateway::tests::closing_after_consume_blocks_the_socket_and_never_restores_the_ticket

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 74 filtered out; finished in 0.00s

```

### T2の点検

- T2 R1 should。受信開始時点のHTTP期限をキュー待機と物理RPC開始に渡し、送信済み開始の遅延応答だけを同じ制御側で回収する。
- T2 R1 should。ブラウザーが先に閉じた場合に、ソケットガードを維持してTungsteniteのCloseを有限時間でフラッシュする。実クライアントでCloseの後にEOFを観測した。

HTTP開始に元の期限を適用しなかった出力。

```text
running 1 test
test web_preview::gateway::transport::actor::tests::an_expired_queued_http_begin_is_never_written_and_the_owner_remains_live ... FAILED

failures:

---- web_preview::gateway::transport::actor::tests::an_expired_queued_http_begin_is_never_written_and_the_owner_remains_live stdout ----

thread 'web_preview::gateway::transport::actor::tests::an_expired_queued_http_begin_is_never_written_and_the_owner_remains_live' (38337) panicked at crates/sodactl/src/web_preview/gateway/transport/actor/tests.rs:182:9:
assertion `left == right` failed
  left: String("preview_http_begin")
 right: "preview_helper_renew"
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace

thread 'web_preview::gateway::transport::actor::tests::an_expired_queued_http_begin_is_never_written_and_the_owner_remains_live' (38337) panicked at crates/sodactl/src/web_preview/gateway/transport/actor/tests.rs:197:5:
assertion `left == right` failed
```

アプリWebSocketをCloseのフラッシュなしで終えた出力。

```text
running 1 test
test web_preview::gateway::transport::tests::gateway_forwards_post_early_sse_and_typed_websocket_on_the_same_control_socket ... FAILED

failures:

---- web_preview::gateway::transport::tests::gateway_forwards_post_early_sse_and_typed_websocket_on_the_same_control_socket stdout ----

thread 'web_preview::gateway::transport::tests::gateway_forwards_post_early_sse_and_typed_websocket_on_the_same_control_socket' (38539) panicked at crates/sodactl/src/web_preview/gateway/transport/tests.rs:243:9:
assertion failed: matches!(app.next().await, Some(Ok(Message::Close(_))))
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    web_preview::gateway::transport::tests::gateway_forwards_post_early_sse_and_typed_websocket_on_the_same_control_socket

```

- T2 R2 should。開始期限を実フラッシュ完了までに適用し、Tungsteniteに積まれた要求でも遅い初送出を許さない。途中で期限に達したソケットの結果は不明として閉じる。送出済みの応答待ちには独立の期限を残した。

実ソケットのフラッシュを応答期限で続けた出力。

```text
running 1 test
test ws_client::tests::buffered_begin_cannot_make_its_first_physical_write_after_the_start_deadline ... FAILED

failures:

---- ws_client::tests::buffered_begin_cannot_make_its_first_physical_write_after_the_start_deadline stdout ----

thread 'ws_client::tests::buffered_begin_cannot_make_its_first_physical_write_after_the_start_deadline' (42625) panicked at crates/sodactl/src/ws_client/tests.rs:260:5:
assertion failed: !seen.await.unwrap()
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    ws_client::tests::buffered_begin_cannot_make_its_first_physical_write_after_the_start_deadline

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 80 filtered out; finished in 0.12s
```

T2の修正箇所の独立再点検は残指摘0件。CLIの81試験が成功した。
