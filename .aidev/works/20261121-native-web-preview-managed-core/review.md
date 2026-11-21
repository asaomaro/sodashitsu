# 独立点検 · 手動・自動で共有するRustプレビューヘルパー

## 要件

- R1 should。実起動のコマンド、AとBの接続、Bだけの閉鎖とAの継続をAC1に記した。
- R1 should。AC2に、表示先の入力元、呼出し元の停止と管理経路切断の個別試験、同じポートへの再接続と上流EOFを記した。
- R1 should。AC3に、既存契約への参照、上限、送信前・送信済み・容量拒否で実際に観測する要求の回数を記した。
- R1 should。AC4に試験用Rustの呼出し元を示し、外部worktreeでの試験コマンドを固定した。

R2の残指摘は0件。

## 設計

- R1 should。実WSの最初のwelcome、UUIDの出所、接続失効時に追加要求が出ない境界を記した。
- R1 should。割当てが通知する実ブラウザーのOriginの出所と、準備通知の各項目を記した。
- R1 should。今回の要求が `start_send` 前か後かで実書込みと結果不明を扱い、確証が無い送信の追送をしないことを明記した。
- R1 should。実ソケットの開始期限・枠とサイズ・失われた返信・容量拒否について、各入力と実受信の件数を明記した。

設計R2の残指摘は0件。

## 構造設計

- R1 should。矢印をクレート依存とし、CLI・共通WSと試験管理役の実際の利用経路を記した。
- R1 should。準備通知をコールバックとし、割当て完了前の停止と接続の回収を記した。
- R1 should。ACを試験に対応付け、管理側とアプリ上流、待受、呼出し元が何を観測するかと外部worktreeのコマンドを記した。

構造設計R2の残指摘は0件。

## タスク

- R1 should。T1に、実WSのwelcome、誤形式・期限時の物理送出なしと、確定拒否・相関不正・送信後の切断の入力を記した。
- R1 should。T2のControlを実WSで動かし、応答が消えた書込み1件と確定容量拒否で全2件以下を観測する条件を記した。
- R1 should。T3の管理役注入と上流実TCP、未完了の割当てで準備通知・待受を作らない条件を記した。

タスクR2の残指摘は0件。

## タスク点検ログ

### T1の点検

- R1 must。フレームのバッファ開始から確定応答まで再利用を止める。期限と呼出し途中の取消の双方で、同じソケットの次の操作が旧要求を流さないことを実TCPで確認する。[conv:regression-negative-control]

次の呼出しを拒否するガードだけを外した際は、両方の旧要求が次の呼出しで物理送出された。復元後に元のファイルとの一致を `cmp` で確認した。

```text
running 1 test

thread 'ws_client::tests::an_ambiguous_buffered_request_cannot_be_flushed_by_a_later_call' (569895) panicked at crates/sodactl/src/ws_client/tests.rs:196:5:
assertion `left == right` failed: a later call flushed the old request
  left: [true, true]
 right: [false, false]
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
test ws_client::tests::an_ambiguous_buffered_request_cannot_be_flushed_by_a_later_call ... FAILED

failures:

failures:
    ws_client::tests::an_ambiguous_buffered_request_cannot_be_flushed_by_a_later_call

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 89 filtered out; finished in 0.13s

error: test failed, to rerun pass `-p sodactl --bin sodactl`
```

T1 R2の残指摘は0件。共有Socketの4件と配布CLIの90件が通った。既存のHTTP upgradeと実TCPの再利用も検証した。

### T2の点検

- R1 must。注入した `Rpc` が返らないか期限内に応答しない場合も、共有入口とControlの双方で期限に到達したら終了する。準備通知を出さず、管理経路と待受の寿命を延ばさない。[conv:regression-negative-control]

負対照では共有入口の応答期限と `Session` の破棄時の停止を外した。無応答と遅延応答、動作中の管理接続の回収がそれぞれ失敗した。復元後に `cmp` で一致を確認した。

```text
---- tests::injected_attachment_is_bounded_and_does_not_publish_late_ready stdout ----

thread 'tests::injected_attachment_is_bounded_and_does_not_publish_late_ready' (602198) panicked at crates/preview-helper/src/tests.rs:267:5:
assertion `left == right` failed
  left: [(false, 6s, false, true), (false, 6s, true, false)]
 right: [(true, 5s, false, true), (true, 5s, false, true)]
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace

---- tests::injected_transport_is_retired_if_session_work_never_replies stdout ----

thread 'tests::injected_transport_is_retired_if_session_work_never_replies' (602199) panicked at crates/preview-helper/src/tests.rs:284:5:
assertion failed: matches!(result, Ok(Err(Error::Call(CallError::Transport))))

---- tests::aborting_a_shared_run_closes_the_active_control_socket stdout ----

thread 'tests::aborting_a_shared_run_closes_the_active_control_socket' (602194) panicked at crates/preview-helper/src/tests.rs:171:10:
called `Result::unwrap()` on an `Err` value: Elapsed(())


failures:
    tests::aborting_a_shared_run_closes_the_active_control_socket
    tests::injected_attachment_is_bounded_and_does_not_publish_late_ready
    tests::injected_transport_is_retired_if_session_work_never_replies

test result: FAILED. 26 passed; 3 failed; 0 ignored; 0 measured; 0 filtered out; finished in 5.28s
```

T2 R2の残指摘は0件。共有クレートは管理クライアント4件とヘルパー29件、CLIは65件が通った。実WebSocketで応答が消えた書込みは1件、確定容量拒否の再試行と合わせた受信は2件だった。

### タスク横断の点検

R1の残指摘は0件。CLIと独立したRust呼出し元で同じセッションを利用し、割当てと終了時に同じ境界を通ることを確認した。独立したRust呼出し元の統合試験4件が通った。

### T4の点検

- R1 should。Activeで閉鎖中の待受を所有表から外す変更だけでも、公開 `run` の停止試験が失敗するようにする。[conv:regression-negative-control]

実WebSocketでActiveが空を返した後、対象のループバック待受を閉鎖直前で保留した。呼出し元を止め、管理接続の終了を待っても `run` は保留された。待受を解放してから初めて `run` が終了し、再接続が拒否された。終了を待つ前に所有表から外す処理だけに戻すと以下で失敗した。復元は `cmp` で確認した。

```text
running 1 test
test gateway_tests::stop_while_active_is_closing_a_display_waits_for_its_listener ... FAILED

failures:

---- gateway_tests::stop_while_active_is_closing_a_display_waits_for_its_listener stdout ----

thread 'gateway_tests::stop_while_active_is_closing_a_display_waits_for_its_listener' (643747) panicked at crates/preview-helper/src/gateway_tests.rs:278:9:
run returned before the closing display listener stopped
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    gateway_tests::stop_while_active_is_closing_a_display_waits_for_its_listener

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 31 filtered out; finished in 1.06s

error: test failed, to rerun pass `-p sodashitsu-preview-helper --lib`
```

T4 R2とタスク横断R2の残指摘は0件。単体32件・統合4件が通った。手動CLIと注入した管理接続の双方が同じ `run` で終了を待つ。

## 最終レビュー R1

- [must] Ready保留中の暫定gatewayとActiveにより閉鎖中のgatewayは、Sessionより先にfutureが破棄された場合に待受のJoinHandleを失う。通常停止の戻りが物理閉鎖を待つよう、どちらも終了までSessionに置く。 — 根拠 `crates/preview-helper/src/session.rs:33–51,164–175,221–241`、`crates/preview-helper/src/gateway.rs:127–143` [conv:-]

T4の負対照では、Ready成功の後に所有させる形と、終了前にJoinHandleを取り出す形を再現した。実ループバックのReady待ちと終了の待ち直しの試験がそれぞれ失敗した。復元後に `cmp` を実行した。

```text
running 2 tests
test gateway::tests::cancelling_shutdown_does_not_detach_the_listener_task ... FAILED
test session::tests::cancelling_a_pending_ready_keeps_the_listener_owned_until_shutdown ... FAILED

failures:

---- gateway::tests::cancelling_shutdown_does_not_detach_the_listener_task stdout ----

thread 'gateway::tests::cancelling_shutdown_does_not_detach_the_listener_task' (639905) panicked at crates/preview-helper/src/gateway/tests.rs:129:5:
a second shutdown did not wait for the listener task
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace

---- session::tests::cancelling_a_pending_ready_keeps_the_listener_owned_until_shutdown stdout ----

thread 'session::tests::cancelling_a_pending_ready_keeps_the_listener_owned_until_shutdown' (639906) panicked at crates/preview-helper/src/session.rs:366:13:
listener was detached while Ready was pending


failures:
    gateway::tests::cancelling_shutdown_does_not_detach_the_listener_task
    session::tests::cancelling_a_pending_ready_keeps_the_listener_owned_until_shutdown

test result: FAILED. 0 passed; 2 failed; 0 ignored; 0 measured; 29 filtered out; finished in 0.00s

error: test failed, to rerun pass `-p sodashitsu-preview-helper --lib`
```

## 最終レビュー R2

残指摘は0件。R1のReady・Activeの後始末を確認した。公開 `run` の通常停止と管理経路の切断はいずれも同じ終了待ちを通る。修正前に失敗する回帰試験3件と、最終候補の外部release起動確認5本を照合した。
