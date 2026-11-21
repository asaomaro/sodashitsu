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

### T3の点検

- T3 R1 should。11秒の監視期限をActiveへの応答待ちに限らず、更新・仕事・起動情報の登録を含む全操作の途中に適用した。
- T3 R1 should。手動ヘルパーは29分の期限を提示して最大30分の判定に時計差の余裕を設ける。登録を拒否された新しい待受だけを閉じる。接続先が30秒遅い照合でも新規2件が通り、撤回した片方だけが閉じた。

監視期限を外し、ヘルパーの提示を30分に戻した出力。

```text
---- web_preview::helper::session::tests::a_pending_action_cannot_outlive_the_active_snapshot stdout ----

thread 'web_preview::helper::session::tests::a_pending_action_cannot_outlive_the_active_snapshot' (57056) panicked at crates/sodactl/src/web_preview/helper/session.rs:258:9:
assertion failed: while_current(Some(until), operation).await.is_err()
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace

---- web_preview::helper::gateway_tests::helper_publishes_reachable_endpoints_removes_only_a_missing_display_and_finishes_on_signal stdout ----

thread 'web_preview::helper::gateway_tests::helper_publishes_reachable_endpoints_removes_only_a_missing_display_and_finishes_on_signal' (57055) panicked at crates/sodactl/src/web_preview/helper/gateway_tests.rs:93:21:
assertion failed: (backend_now +
                1..=backend_now +
                offers::MAX_LIFETIME_MS).contains(&endpoint.expires_at_ms())

thread 'web_preview::helper::gateway_tests::helper_publishes_reachable_endpoints_removes_only_a_missing_display_and_finishes_on_signal' (57055) panicked at crates/sodactl/src/web_preview/helper/gateway_tests.rs:140:10:
called `Option::unwrap()` on a `None` value
```

- T3 R2 should。Activeと初回Readyの期限を制御RPCの受付前から計り、Bが撤回直前に出した応答の通信遅延で期限を延ばさない。

Activeの監視基準を受信時刻に戻した出力。

```text
running 1 test
test web_preview::helper::session::tests::a_late_valid_reply_does_not_extend_snapshot_freshness ... FAILED

failures:

---- web_preview::helper::session::tests::a_late_valid_reply_does_not_extend_snapshot_freshness stdout ----

thread 'web_preview::helper::session::tests::a_late_valid_reply_does_not_extend_snapshot_freshness' (61334) panicked at crates/sodactl/src/web_preview/helper/session.rs:306:9:
assertion failed: session.last_active.elapsed() >= Duration::from_millis(60)
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    web_preview::helper::session::tests::a_late_valid_reply_does_not_extend_snapshot_freshness

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 83 filtered out; finished in 0.08s

```

T3の修正箇所の独立再点検は残指摘0件。関連CLI19件、プロトコル21件、実制御WSの追加2件が成功した。

### T4の実装観測

A・Bを配布経路の `soda serve` から起動して手動ヘルパーを接続し、開発ビルドで実Chromium・実OpenSSHの起動確認が通過した。最初の試行ではPlaywrightが合成した親応答をChromiumがループバックとみなさず、LNAでフレームを拒否した。実HTTPで親Originを提供し、iframeの許可を案件のOriginに限定して解決した。利用者が操作するVueの起動導線は別作業。

Bの負荷を掛けている間もAの同じ端末WSの確認応答が期限内に返るよう、観測中はその接続を専任スレッドで読み続けている。仮のBテストバックエンドは別用途の停止前処理を待っていたため、A・Bとも製品バイナリに揃えた。

### 横断点検

- Cross R1 must。開始時にストリーム固有の取消枠を確保する。取消専用キューは更新・仕事・稼働中一覧の枠から独立しており、一度に33本が閉じても健全な別ストリームと同じ管理WSが続く。通常の上流同時接続枠より多いローカル終了保留を再現する対照は、元の32件キューに戻すと `Transport` で失敗する。
- Cross R1 should。実OpenSSH Bで、Chromiumが持つ正しいゲートウェイCookieを使い、別OriginのPOSTとアプリWSを実HTTPで拒否する。403とCookie再発行なしを確認し、アプリに届いた要求数が増えず、同じブラウザーの正しいWSが開始できることを観測した。

取消を元の32件制御キューに戻した出力。

```text
running 1 test
test web_preview::gateway::transport::actor::tests::a_burst_of_stream_closures_cannot_close_the_healthy_display ... FAILED

failures:

---- web_preview::gateway::transport::actor::tests::a_burst_of_stream_closures_cannot_close_the_healthy_display stdout ----

thread 'web_preview::gateway::transport::actor::tests::a_burst_of_stream_closures_cannot_close_the_healthy_display' (98970) panicked at crates/sodactl/src/web_preview/gateway/transport/actor/tests.rs:274:28:
called `Result::unwrap()` on an `Err` value: Transport
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    web_preview::gateway::transport::actor::tests::a_burst_of_stream_closures_cannot_close_the_healthy_display

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 84 filtered out; finished in 0.11s

error: test failed, to rerun pass `-p sodactl --bin sodactl`
```

- Cross R2 must。取消だけでなく開始・リース・案件確認を含む既存の20回/秒を満たす。送信量の計算は直前の応答時刻から行い、案件確認は取消より優先する。33件の連続取消を送る試験でも、実サーバーと同じ制御枠を適用し、別ストリームの読取りを待たせない。

取消の送信間隔だけを外した出力。

```text
running 1 test
test web_preview::gateway::transport::actor::tests::a_burst_of_stream_closures_cannot_close_the_healthy_display ... FAILED

failures:

---- web_preview::gateway::transport::actor::tests::a_burst_of_stream_closures_cannot_close_the_healthy_display stdout ----

thread 'web_preview::gateway::transport::actor::tests::a_burst_of_stream_closures_cannot_close_the_healthy_display' (107479) panicked at crates/sodactl/src/web_preview/gateway/transport/actor/tests.rs:219:13:
server control budget exceeded
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace

thread 'web_preview::gateway::transport::actor::tests::a_burst_of_stream_closures_cannot_close_the_healthy_display' (107479) panicked at crates/sodactl/src/web_preview/gateway/transport/actor/tests.rs:302:16:
called `Result::unwrap()` on an `Err` value: JoinError::Panic(Id(1), "server control budget exceeded", ...)


failures:
    web_preview::gateway::transport::actor::tests::a_burst_of_stream_closures_cannot_close_the_healthy_display

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 84 filtered out; finished in 1.84s
```

横断修正の独立再点検は残指摘0件。CLI85件が成功した。実ChromiumとOpenSSHで、Bの23ソケットを個別に照合して閉鎖し、同じ手動ヘルパーに属するB2が応答を続けた。その後、HTTPとアプリWSを混在させたB2を実SSH切断で回収し、Aの同じアプリWS・端末WSが接続を維持した。

## 最終レビュー R1

- [should] 汎用枠を待つ開始が共通データキューの受信を止め、取消が続く間、既存の別ストリームの独立したデータ枠を使えなくなる。開始待ちの分離と、既存の読取りと開始待ちが重なる対照が必要。 [conv:-]
- [should] SSE以外のHTTPの120秒期限が応答生成にだけ掛かり、ブラウザーへの物理書込みに届かない。TCPが詰まった際に期限後の送出を止め、物理ソケットとアプリ枠を回収する必要がある。 [conv:-]

開始の前に古い共通キューへ戻した出力。汎用枠待ちの開始が入り、健全なストリームへの応答より先に開始が送られた。

```text
running 1 test
test web_preview::gateway::transport::actor::tests::a_burst_of_stream_closures_cannot_close_the_healthy_display ... FAILED

failures:

---- web_preview::gateway::transport::actor::tests::a_burst_of_stream_closures_cannot_close_the_healthy_display stdout ----

thread 'web_preview::gateway::transport::actor::tests::a_burst_of_stream_closures_cannot_close_the_healthy_display' (134989) panicked at crates/sodactl/src/web_preview/gateway/transport/actor/tests.rs:273:31:
unexpected management RPC preview_ws_begin
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace

thread 'web_preview::gateway::transport::actor::tests::a_burst_of_stream_closures_cannot_close_the_healthy_display' (134989) panicked at crates/sodactl/src/web_preview/gateway/transport/actor/tests.rs:320:37:
called `Result::unwrap()` on an `Err` value: Transport


failures:
    web_preview::gateway::transport::actor::tests::a_burst_of_stream_closures_cannot_close_the_healthy_display

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 85 filtered out; finished in 3.58s

```

物理期限を外した出力。停止していた実TCPを期限後に再開すると、保留していたHTTP応答が届いた。

```text
running 1 test
test web_preview::gateway::transport::tests::stalled_non_sse_browser_loses_its_physical_socket_and_returns_the_application_slot ... FAILED

failures:

---- web_preview::gateway::transport::tests::stalled_non_sse_browser_loses_its_physical_socket_and_returns_the_application_slot stdout ----

thread 'web_preview::gateway::transport::tests::stalled_non_sse_browser_loses_its_physical_socket_and_returns_the_application_slot' (135320) panicked at crates/sodactl/src/web_preview/gateway/transport/tests.rs:331:5:
assertion failed: received.is_empty()
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    web_preview::gateway::transport::tests::stalled_non_sse_browser_loses_its_physical_socket_and_returns_the_application_slot

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 85 filtered out; finished in 0.44s

```

## 最終レビュー R2

独立コンテキストで `300b4a5c..0bb94f23` を再点検した。開始とデータの待ち行列の分離、通常HTTPの物理期限と枠の回収、SSEの期限切替を確認した。残指摘0件。
