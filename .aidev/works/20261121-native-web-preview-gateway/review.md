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
