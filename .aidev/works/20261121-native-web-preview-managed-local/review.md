# 独立点検 · サーバー内のWebプレビューヘルパー管理接続

## 要件

- R1 should。今回の入口は試験から使うサーバー内の接続に限定することを明記した。
- R1 should。新規プロセス・PTY・認証ファイル・管理待受の観測範囲と、予定する転送待受1件を記した。
- R1 should。現行・失効済みの表示IDの入力元と、受付前・公開前・書込み応答喪失を区別し、通知・上流書込みの数を合わせた。
- R1 should。実SSEとWSを開いたまま各停止を再現し、待受・上流・実行をどこから観測するかと、個別閉鎖で維持する他の表示・端末を記した。

要件R2の残指摘は0件。

## 設計

- R1 should。`start_by` は初回送出のみ、公開は `reply_by` と受付から4秒を上限とした。
- R1 should。結果を引き渡す順序を公開点で固定し、その前に失効した結果とゲートを処分する条件を記した。
- R1 should。runtimeの停止で新規を拒否する時点、論理権限を失効する時点、枠を返す条件を記した。
- R1 should。受付の等号、公開直前の失効、送信後の応答喪失で観測する件数と結果を記した。

- R2 should。初回Ready通知の確定自体も元接続とrunのガードの内側で行うと記した。

## 構造設計

- R1 should。管理切断・ログアウトとiframeから到達する実上流の経路を図に加えた。
- R1 should。元WS、専用IDによるプレビュー権限、物理回収まで保持する登録枠を区別した。
- R1 should。AC1・AC3の試験を止める役、前後を比較する対象、各物理経路の観測元を記した。

構造設計R2の残指摘は0件。

## タスク

- R1 should。元WSの切断と表示許可の取消を別々の入力にし、照合前・照合後の失効を記した。
- R1 should。共用処理を単独で呼ぶ試験の実リースと、実入口で再確認する範囲を記した。
- R1 should。停止時の新規登録拒否と、物理閉鎖の前後で枠が保持・返却されることを記した。
- R1 should。外部worktreeの起動コマンドと、予定する転送用待受と管理待受の差を記した。

タスクR2の残指摘は0件。

## タスク点検ログ

### T1

- R1 should。現行表示の期限を所有元・runの公開ガードの内側でも確認し、ガードを待つ間に期限へ達した表示には能力を発行しない。[conv:-]

T1 R2の残指摘は0件。通常の6件に加え、修正後のサーバープレビュー70件が通った。別WS・別ログインの専用接続、許可取消、元WSの閉鎖、旧runのUUIDを試験した。

### T2

- R1 should。上流を取り消した後の成功応答にも、初回割当てまたは更新で取得した現行の表示・run・ヘルパーの公開ガードを掛けた。個別の表示が閉じた場合の確定した失効は別に扱い、他の現行表示の接続を維持できる。[conv:regression-negative-control]

取消返信の負対照では、実アプリWSの取消後に返信だけを保留し、元のrunを停止した。取消返信を現行の割当てで検査する箇所だけを外すと、失効済みrunの成功を返した。試験後は元の実装へ復元し `cmp` で一致を確認した。

```text
running 1 test
test runtime::panes::hub::topology::tests::reports::preview_helper_ws::managed::preview_managed_local_does_not_publish_a_cancel_receipt_for_an_ended_run ... FAILED

failures:

---- runtime::panes::hub::topology::tests::reports::preview_helper_ws::managed::preview_managed_local_does_not_publish_a_cancel_receipt_for_an_ended_run stdout ----

thread 'runtime::panes::hub::topology::tests::reports::preview_helper_ws::managed::preview_managed_local_does_not_publish_a_cancel_receipt_for_an_ended_run' (732338) panicked at crates/server/src/runtime/panes/tests/preview_managed_local.rs:336:5:
assertion `left == right` failed
  left: Ok(Some(Object {"removed": Bool(true)}))
 right: Err(Transport)
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    runtime::panes::hub::topology::tests::reports::preview_helper_ws::managed::preview_managed_local_does_not_publish_a_cancel_receipt_for_an_ended_run

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 1090 filtered out; finished in 0.26s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

T2 R2の残指摘は0件。復元したプレビュー試験75件と、内部接続の焦点試験6件が通った。実上流の書込みの受信1件、旧runの取消返信なし、開始前期限・途中取消と独立した応答期限を観測した。

### T3

- R1 must。停止要求で起動通知のゲートと内部接続のプレビュー権限を同期的に閉じ、その接続枠は全待受が終わるまで実行側が保持する。
- R1 should。最初に確定した割当てのゲートと更新される期限を監視し、元WSとrunが続く場合も表示許可だけの取消で止める。
- R1 should。実Attachの応答を受け取った後、初回準備通知の公開検査前を保留して停止とrun失効を個別に試験する。[conv:regression-negative-control]

最初の物理待受試験は、試験の20msポーリングが実管理WSの毎秒20件を超えた。100ms間隔に修正し、待受の閉鎖保留とサーバーの終了待ちを確認した。

- R2 should。起動通知を閉じた後、専用接続を失効させるより先に正常停止を通知する。停止から戻る前に権限を同期的に閉じる。稼働中の共有ヘルパーでは停止が優先される。

停止時の専用権限を即時に閉じる処理、受領後に準備通知を公開するガード、表示許可の停止通知を外した。別々の試験で、停止権限の残留、停止したrunの準備通知、取消後の待受回収遅れを検出した。ソースの復元後に `cmp` で一致を確認した。

```text
running 10 tests
test runtime::panes::hub::topology::tests::reports::preview_helper_ws::managed::preview_managed_local_owned_run_stops_without_sending_pending_readiness ... FAILED
test runtime::panes::hub::topology::tests::reports::preview_helper_ws::managed::preview_managed_local_does_not_repeat_an_upstream_write_with_a_lost_result ... ok
test runtime::panes::hub::topology::tests::reports::preview_helper_ws::managed::preview_managed_local_cancellation_retires_a_started_call ... ok
test runtime::panes::hub::topology::tests::reports::preview_helper_ws::managed::preview_managed_local_does_not_publish_a_cancel_receipt_for_an_ended_run ... ok
test runtime::panes::hub::topology::tests::reports::preview_helper_ws::managed::preview_managed_local_ready_rechecks_the_run_after_receiving_attach ... FAILED
test runtime::panes::hub::topology::tests::reports::preview_helper_ws::managed::preview_managed_local_withholds_a_committed_attach_when_its_viewer_or_run_ends ... ok
test runtime::panes::hub::topology::tests::reports::preview_helper_ws::preview_managed_local_resolves_only_its_live_viewer_before_attach ... ok
test runtime::panes::hub::topology::tests::reports::preview_helper_ws::managed::preview_managed_local_treats_a_start_cutoff_separately_from_the_reply ... ok
test runtime::panes::hub::topology::tests::reports::preview_helper_ws::managed::preview_managed_local_runtime_drain_waits_for_the_bound_listener ... ok
test runtime::panes::hub::topology::tests::reports::preview_helper_ws::managed::preview_managed_local_unwatch_stops_the_helper_and_retains_the_manager ... FAILED

failures:

---- runtime::panes::hub::topology::tests::reports::preview_helper_ws::managed::preview_managed_local_owned_run_stops_without_sending_pending_readiness stdout ----

thread 'runtime::panes::hub::topology::tests::reports::preview_helper_ws::managed::preview_managed_local_owned_run_stops_without_sending_pending_readiness' (755499) panicked at crates/server/src/runtime/panes/tests/preview_managed_local.rs:509:5:
assertion failed: ConnectionGrant::publish_preview_owners(&[(&connection, None)],
        || ()).is_err()
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace

---- runtime::panes::hub::topology::tests::reports::preview_helper_ws::managed::preview_managed_local_ready_rechecks_the_run_after_receiving_attach stdout ----

thread 'runtime::panes::hub::topology::tests::reports::preview_helper_ws::managed::preview_managed_local_ready_rechecks_the_run_after_receiving_attach' (755528) panicked at crates/server/src/runtime/panes/tests/preview_managed_local.rs:594:5:
assertion failed: timeout(WAIT, managed.ready()).await.unwrap().is_err()

---- runtime::panes::hub::topology::tests::reports::preview_helper_ws::managed::preview_managed_local_unwatch_stops_the_helper_and_retains_the_manager stdout ----

thread 'runtime::panes::hub::topology::tests::reports::preview_helper_ws::managed::preview_managed_local_unwatch_stops_the_helper_and_retains_the_manager' (755559) panicked at crates/server/src/runtime/panes/tests/preview_managed_local.rs:640:41:
called `Result::unwrap()` on an `Err` value: Elapsed(())


failures:
    runtime::panes::hub::topology::tests::reports::preview_helper_ws::managed::preview_managed_local_owned_run_stops_without_sending_pending_readiness
    runtime::panes::hub::topology::tests::reports::preview_helper_ws::managed::preview_managed_local_ready_rechecks_the_run_after_receiving_attach
    runtime::panes::hub::topology::tests::reports::preview_helper_ws::managed::preview_managed_local_unwatch_stops_the_helper_and_retains_the_manager

test result: FAILED. 7 passed; 3 failed; 0 ignored; 0 measured; 1085 filtered out; finished in 4.01s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

修正したT3の焦点試験10件が通った。2回目の停止順だけの指摘は修正し、T4の稼働済みヘルパーの正常停止と横断レビューで確かめる。

### タスク横断

- R1 should。実上流の書込みを観測した後、返信フックを解除せず実際の `reply_by` まで待ち、新しい期限付きの後続を送って拒否と物理送出1件を確認する。
- R1 should。別端末に入力した文字を専用の子シェルが変換して出力し、その文字列を既存の端末描画から読む。入力echoだけでは合格しない。
- R1 should。隔離した状態ディレクトリのパスを再帰的に検査し、既存認証ファイルの内容の一致も検査する。認証データは試験ログへ出力しない。

横断R2の残指摘は0件。隔離の実TCP結合1件で四つの停止原因と独立端末を確認した。プレビューの回帰79件が通った。隔離して別の実行にする結合試験とOpenSSHの専用バックエンドは通常の絞り込みでignore。

## 最終レビュー R1

残指摘は0件。現行viewerとローカル起動元の照合、共有管理処理の期限、公開時の割当ての確認、明示停止・表示許可取消と全待受に対するリース保持を確認した。最終候補の隔離状態と4種類の停止、既存CLIの実ChromiumとOpenSSHを照合した。
