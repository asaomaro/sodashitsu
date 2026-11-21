# 検証 · エージェント会話の受取りとPJ保存

## T1 · 受取り要求

終了位置の加算上限を追加する前に、境界テストが拒否不足を検出した。

```text
running 1 test
test agent_transfer::tests::import_chunk_cannot_cross_the_end_of_its_resource ... FAILED

failures:

---- agent_transfer::tests::import_chunk_cannot_cross_the_end_of_its_resource stdout ----

thread 'agent_transfer::tests::import_chunk_cannot_cross_the_end_of_its_resource' (1104236) panicked at crates/protocol/src/agent_transfer/tests.rs:299:9:
assertion failed: matches!(ImportChunk::parse(value), Err(wire::Error::InputLimit))
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    agent_transfer::tests::import_chunk_cannot_cross_the_end_of_its_resource

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 67 filtered out; finished in 0.00s

error: test failed, to rerun pass `-p sodashitsu-protocol --lib`
```

修正後のprotocolはライブラリー68件、frames 5件、native JSON 9件が成功。

## T2 · 完成した記録の検証

UTF-8の検査を一時的に置換読取りに変えると、不正バイトを含むオブジェクトの受理を検出した。実装を元に戻し、変更前のファイルと `cmp` で一致を確認した。

```text
running 1 test
test source::export::tests::rejects_incomplete_jsonl_wrong_engine_and_session_and_invalid_memory ... FAILED

failures:

---- source::export::tests::rejects_incomplete_jsonl_wrong_engine_and_session_and_invalid_memory stdout ----

thread 'tokio-rt-worker' (1108531) panicked at crates/agent-usage/src/source/export/tests.rs:444:60:
called `Result::unwrap_err()` on an `Ok` value: ()
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace

thread 'source::export::tests::rejects_incomplete_jsonl_wrong_engine_and_session_and_invalid_memory' (1108530) panicked at crates/agent-usage/src/source/tests.rs:42:42:
Error { kind: WorkerPanic, stage: Operation, os_code: None, effect: None, cleanup_incomplete: false }


failures:
    source::export::tests::rejects_incomplete_jsonl_wrong_engine_and_session_and_invalid_memory

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 41 filtered out; finished in 0.00s

error: test failed, to rerun pass `-p sodashitsu-agent-usage --lib`
```

修正後のagent-usageは42件成功。両エンジンでUTF-8が64KiBの境界をまたぐ試験、原文のdigest、完結行とメモ範囲を確認した。

## T3 · 指定PJへの作成専用公開

実サーバーfixtureの公開試験5件と作業メモ1件が成功。公開名の衝突で既存バイトを維持し、最初の物理確認と公開受付の間、公開受付と最後の確認の間で旧PJと新PJに完成物が出ないことを確認した。準備名の差し替えと未知データは残し、親同期だけ失敗させた場合は公開された具体的な3ファイルとReplaced効果を得た。作業メモ200件とhandoff及び準備の共存、201件目拒否、本文を確認した。persistのioテストは72件とdoctest 2件成功。サーバーのcheckは成功し、アーカイブの入口はT4で接続する。

## T4 · 索引、共有枠、期限

転送試験16件が成功。早すぎる完了と片の検証失敗の後は元の位置に送信でき、物理片の途中でI/Oが失敗すると受取りを失効させた。共有4枠には書き出しと受取りが2件ずつ入り、切断後の物理I/O回収前の5件目を拒否し、回収後に新たに開始できた。実時間を進めて開始10秒、片4秒、完了30秒、受領後5分を区別した。公開受付後は期限で応答が不明になっても同じ公開先に一件残った。

プール登録失敗時の復元だけを外すと、同じ位置を保持できないことをテストが検出した。変更を戻して元の内容と一致した。

```text
running 1 test
test runtime::work_transfer::import::tests::a_full_physical_pool_preserves_the_same_upload_position_for_retry ... FAILED

failures:

---- runtime::work_transfer::import::tests::a_full_physical_pool_preserves_the_same_upload_position_for_retry stdout ----

thread 'runtime::work_transfer::import::tests::a_full_physical_pool_preserves_the_same_upload_position_for_retry' (1135500) panicked at crates/server/src/runtime/work_transfer/import/tests.rs:405:9:
assertion `left == right` failed
  left: 4
 right: 3
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    runtime::work_transfer::import::tests::a_full_physical_pool_preserves_the_same_upload_position_for_retry

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 974 filtered out; finished in 0.05s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

## T5 · 通常WSと選択中の中継

通常WSの実サーバー結合5件と実中継の入力フィルター1件が成功。両エンジンの上限片、別WS所有者と不正位置、完成物の既存HTTP確認、PJ設定の変更、同期失敗、公開後完了返信の喪失、他メソッドの大きな入力を観測した。実OpenSSHの悪い片と最大長の確認はT6。

## T6 · 実OpenSSHと受領手順

開発ビルドのAとBを隔離したOpenSSHで接続した。AからClaude Code・Codexの64KiBちょうどの片と末尾を送り、Bにだけ原文・案内・メモを保存し、独立SHA-256と中継HTTPで確認した。別メソッドおよび非canonicalの大きな片ではAからBへアプリケーションのフレームが出ない。計測用Bは全片検証後に公開受付を止め、Bの物理Peer終了を確かめてから回収した。新しい選択で旧受領IDを拒否し、既存の一件が読め、新規完成物と準備名が残らないことを確認した。配布候補の別作業ツリーでの再現はtest工程に記録する。

## 横断レビューの回帰確認

受付の手前で25ms止め、受領後の5分を持つことと、経過後の旧IDと枠の撤去を確認した。期限の計算だけを受付より前へ戻すと下記の失敗になった。元ファイルに復元し、`cmp` とgit差分で一致を確認した。

```text
running 1 test
test runtime::work_transfer::import::tests::upload_lifetime_starts_after_the_registration_wait ... FAILED

failures:

---- runtime::work_transfer::import::tests::upload_lifetime_starts_after_the_registration_wait stdout ----

thread 'runtime::work_transfer::import::tests::upload_lifetime_starts_after_the_registration_wait' (1186017) panicked at crates/server/src/runtime/work_transfer/import/tests.rs:460:5:
assertion failed: watch.expires >= before_registration + LIFETIME
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    runtime::work_transfer::import::tests::upload_lifetime_starts_after_the_registration_wait

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 982 filtered out; finished in 0.12s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

## 配布候補の別作業ツリーでの検証

`b2f421c3` を新しいユーザー用の隔離環境でreleaseから確認した。実OpenSSHのA/B両経路、サーバーライブラリー972件・実ランタイム7件、agent-usage 42件、protocol 82件、persist 72件とdoctest 2件が成功した。ライブラリーにはignoredが10件あり、この作業の実OpenSSH専用backend 1件を専用スモークで起動した。他の9件は既存の専用fixture向け。元の作業ツリーと稼働中のサービスは変更していない。

## 受け入れ基準ごとの判定

| 基準 | 判定 | 証拠 |
| --- | --- | --- |
| AC1 | PASS | ClaudeとCodexを通常WSと実SSHのBへ送り、片の最大・末尾、原文、独立SHA-256、案内の現在PJと会話ID、メモを照合した。 |
| AC2 | PASS | 別接続、資源順と位置、非canonical Base64、申告量、SHA-256、UTF-8・JSONL・会話ID、予約名と重複、同名の保存先を検証した。受理前の入力エラーやプール混雑は旧位置を維持し、実書込みに失敗すると既知の受領IDを取り除いた。 |
| AC3 | PASS | 初回I/O、受付前の切断・期限と実枠回収、設定変更と物理差し替え、親同期の失敗、配置後の応答喪失、既存APIでの参照を個別に操作した。 |
| AC4 | PASS | 実OpenSSHでAからBへ送り、Aに完成物がないことを確かめた。Bの全片検証の後に物理Peerを切り、繋ぎ直して旧IDの拒否と保存件数不変を確認した。 |

## 未検証の穴

Linux GNUの実ファイルシステムで検証した。非GNU Linuxの受付拒否は構成チェックで確認し、非GNUのバイナリー実行は未検証。標準履歴登録と一括運搬のCLIは親計画の後続作業。

## 起動確認

修正候補 `d581048f` のコミットに切り替えた別作業ツリーで、影響範囲の17件・実WSの5件・中継上限の1件と、両方のOpenSSHスモークをもう一度通した。既存の作業ツリーの一時スモーク設定を復元した。

```text
Previous HEAD position was b2f421c3 test(transfer): verify received handoffs over real OpenSSH
HEAD is now at d581048f fix(transfer): start receipt expiry at registration
smoke: 20261121-native-agent-session-import
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && /home/asaomaro/.cargo/bin/cargo fmt -- --check
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && ./scripts/smoke --agent-session-import
ok isolated OpenSSH: A Claude/Codex -> B archive, real bytes/notes, method-limited 64KiB input
ok isolated OpenSSH: B verified every byte, physical disconnect before publication, old receipt rejected
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && /home/asaomaro/.cargo/bin/cargo test --release --offline --locked -p sodashitsu-server --lib runtime::work_transfer
    Finished `release` profile [optimized] target(s) in 0.12s
     Running unittests src/lib.rs (target/release/build/sodashitsu-server/b710ea0e79bc4648/out/sodashitsu_server-b710ea0e79bc4648)

running 17 tests
test runtime::work_transfer::import::tests::a_failed_partial_write_or_reply_discards_the_receipt_and_file ... ok
test runtime::work_transfer::import::tests::upload_and_export_share_capacity_until_the_lost_upload_physically_returns ... ok
test runtime::work_transfer::tests::transfer_capacity_retains_disconnected_real_capture_until_physical_settlement ... ok
test runtime::work_transfer::tests::transfer_start_deadline_discards_unregistered_snapshot_after_physical_capture ... ok
test runtime::work_transfer::tests::transfer_file_is_anonymous_and_visible_to_its_only_connection ... ok
test runtime::work_transfer::tests::transfer_timer_and_real_connection_drop_remove_idle_spool ... ok
test runtime::work_transfer::import::tests::upload_lifetime_starts_after_the_registration_wait ... ok
test runtime::work_transfer::archive::tests::archive_keeps_the_confirmed_rename_when_sync_fails ... ok
test runtime::work_transfer::archive::tests::archive_rejects_a_staging_name_replaced_by_another_directory ... ok
test runtime::work_transfer::import::tests::a_full_physical_pool_preserves_the_same_upload_position_for_retry ... ok
test runtime::work_transfer::archive::tests::archive_preserves_unknown_staging_content_and_rejects_unaccepted_placement ... ok
test runtime::work_transfer::import::tests::a_deadline_after_acceptance_leaves_one_durable_result_to_observe ... ok
test runtime::work_transfer::import::tests::transport_deadlines_distinguish_requests_from_the_receipt_lifetime ... ok
test runtime::work_transfer::archive::tests::archive_places_all_entries_at_once_and_never_overwrites ... ok
test runtime::work_transfer::import::tests::upload_rejects_wrong_owner_and_position_then_continues_at_the_same_offset ... ok
test runtime::work_transfer::tests::transfer_deadlines_keep_real_read_ownership_and_prioritize_session_expiry ... ok
test runtime::work_transfer::archive::tests::archive_revalidates_same_path_replacement_before_and_after_acceptance ... ok

test result: ok. 17 passed; 0 failed; 0 ignored; 0 measured; 966 filtered out; finished in 0.58s

$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && /home/asaomaro/.cargo/bin/cargo test --release --offline --locked -p sodashitsu-server --lib import_ws::
    Finished `release` profile [optimized] target(s) in 0.19s
     Running unittests src/lib.rs (target/release/build/sodashitsu-server/b710ea0e79bc4648/out/sodashitsu_server-b710ea0e79bc4648)

running 6 tests
test runtime::panes::hub::topology::tests::reports::import_ws::import_openssh_fixture_backend ... ignored, started by the isolated OpenSSH smoke
test runtime::panes::hub::topology::tests::reports::import_ws::real_upload_websocket_keeps_the_large_input_exception_method_specific ... ok
test runtime::panes::hub::topology::tests::reports::import_ws::real_upload_websocket_does_not_publish_after_workspace_configuration_changes ... ok
test runtime::panes::hub::topology::tests::reports::import_ws::real_upload_websocket_returns_only_the_receipt_after_an_uncertain_sync ... ok
test runtime::panes::hub::topology::tests::reports::import_ws::real_upload_websocket_reports_nothing_after_the_finished_owner_loses_its_connection ... ok
test runtime::panes::hub::topology::tests::reports::import_ws::real_upload_websocket_archives_both_engines_on_the_selected_project ... ok

test result: ok. 5 passed; 0 failed; 1 ignored; 0 measured; 977 filtered out; finished in 0.30s

$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && /home/asaomaro/.cargo/bin/cargo test --release --offline --locked -p sodashitsu-server --lib relayed_uploads_accept_only_valid_large_chunks
    Finished `release` profile [optimized] target(s) in 0.09s
     Running unittests src/lib.rs (target/release/build/sodashitsu-server/b710ea0e79bc4648/out/sodashitsu_server-b710ea0e79bc4648)

running 1 test
test runtime::machines::proxy::websocket::tests::relayed_uploads_accept_only_valid_large_chunks ... ok

test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 982 filtered out; finished in 0.00s

$ test -z "$(git -C /tmp/soda-native-live-external-omw5fkrr/worktree status --porcelain)"
smoke: pass (exit 0, 6 本)
```

## 独立最終R1の回帰

開始済みBの受領IDに不正な64KiB相当の片を送る試験で、修正前の別作業ツリー `d581048f` のA/Bバイナリーを使用した。Aの拒否で中継が閉じ、入力エラーを受信できないことを検出した。

```text
Traceback (most recent call last):
  File "<stdin>", line 5, in <module>
  File "/workspaces/sodashiitsu-rust/scripts/smoke_agent_import.py", line 224, in run
    observe_relay_limits(url, cookie, instance, peer, aterm, target, data,
  File "/workspaces/sodashiitsu-rust/scripts/smoke_agent_import.py", line 131, in observe_relay_limits
    receipt = start_and_copy(source_socket, terminal, target, source, bwork,
              ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
  File "/workspaces/sodashiitsu-rust/scripts/smoke_agent_import.py", line 54, in start_and_copy
    before_first_part(b, params)
  File "/workspaces/sodashiitsu-rust/scripts/smoke_agent_import.py", line 119, in invalid_before_first_part
    rejected = socket.request(299, CHUNK_METHOD, bad, maximum=INPUT_BYTES)
               ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
  File "/workspaces/sodashiitsu-rust/scripts/native_ws.py", line 65, in request
    event=self.event()
          ^^^^^^^^^^^^
  File "/workspaces/sodashiitsu-rust/scripts/native_ws.py", line 45, in event
    opcode,data=self.frame();assert opcode==1
                ^^^^^^^^^^^^
  File "/workspaces/sodashiitsu-rust/scripts/native_ws.py", line 38, in frame
    header=self.exact(2);assert header[0]&0x80 and not header[1]&0x80
           ^^^^^^^^^^^^^
  File "/workspaces/sodashiitsu-rust/scripts/native_ws.py", line 23, in exact
    part=self.socket.recv(count-len(result));assert part,'unexpected websocket EOF';result+=part
                                                    ^^^^
AssertionError: unexpected websocket EOF
```

Aのエラーを毎回優先する状態に一時的に戻すと、Bの応答が既に処理可能でも二件目のAのエラーが先になることを検出した。コードを元に戻し、保存した修正版と一致を確認した。

```text
running 1 test
test runtime::machines::proxy::websocket::tests::relay_delivers_a_ready_remote_response_between_refilled_local_errors ... FAILED

failures:

---- runtime::machines::proxy::websocket::tests::relay_delivers_a_ready_remote_response_between_refilled_local_errors stdout ----

thread 'runtime::machines::proxy::websocket::tests::relay_delivers_a_ready_remote_response_between_refilled_local_errors' (1224895) panicked at crates/server/src/runtime/machines/proxy/websocket.rs:639:9:
assertion failed: matches!(next_downstream(&mut remote, &mut rejected, &mut remote_first).await,
    Ok(Downstream::Remote(RemoteMessage::Text(text))) if text.as_str() ==
    "B response")
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    runtime::machines::proxy::websocket::tests::relay_delivers_a_ready_remote_response_between_refilled_local_errors

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 983 filtered out; finished in 0.00s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

修正後の中継WS試験5件が成功した。先に大きい不正片をAの入力エラーに変えた段階でも、開発ビルドの実SSHで同じ受領ID・位置からの送信とBへの保存を観測した。最終コミットは別作業ツリーのreleaseでもう一度実SSHを通す。

修正候補 `bf6aa43f` を別作業ツリーに展開してreleaseから再検証した。実SSHでAの不正片エラーとBのping応答が届き、Bへ不正本文なし、同じ受領IDとoffsetで修正した片を続けて完成物を読めた。公開受付前の物理切断も再確認した。

```text
Previous HEAD position was d581048f fix(transfer): start receipt expiry at registration
HEAD is now at bf6aa43f fix(transfer): preserve uploads after relayed chunk rejection
smoke: 20261121-native-agent-session-import
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && /home/asaomaro/.cargo/bin/cargo fmt -- --check
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && ./scripts/smoke --agent-session-import
ok isolated OpenSSH: A Claude/Codex -> B archive, real bytes/notes, method-limited 64KiB input and same-receipt retry
ok isolated OpenSSH: B verified every byte, physical disconnect before publication, old receipt rejected
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && /home/asaomaro/.cargo/bin/cargo test --release --offline --locked -p sodashitsu-server --lib runtime::work_transfer
    Finished `release` profile [optimized] target(s) in 0.13s
     Running unittests src/lib.rs (target/release/build/sodashitsu-server/b710ea0e79bc4648/out/sodashitsu_server-b710ea0e79bc4648)

running 17 tests
test runtime::work_transfer::tests::transfer_timer_and_real_connection_drop_remove_idle_spool ... ok
test runtime::work_transfer::tests::transfer_start_deadline_discards_unregistered_snapshot_after_physical_capture ... ok
test runtime::work_transfer::import::tests::upload_and_export_share_capacity_until_the_lost_upload_physically_returns ... ok
test runtime::work_transfer::import::tests::a_failed_partial_write_or_reply_discards_the_receipt_and_file ... ok
test runtime::work_transfer::tests::transfer_capacity_retains_disconnected_real_capture_until_physical_settlement ... ok
test runtime::work_transfer::tests::transfer_file_is_anonymous_and_visible_to_its_only_connection ... ok
test runtime::work_transfer::import::tests::upload_lifetime_starts_after_the_registration_wait ... ok
test runtime::work_transfer::archive::tests::archive_keeps_the_confirmed_rename_when_sync_fails ... ok
test runtime::work_transfer::import::tests::a_deadline_after_acceptance_leaves_one_durable_result_to_observe ... ok
test runtime::work_transfer::import::tests::a_full_physical_pool_preserves_the_same_upload_position_for_retry ... ok
test runtime::work_transfer::archive::tests::archive_rejects_a_staging_name_replaced_by_another_directory ... ok
test runtime::work_transfer::import::tests::transport_deadlines_distinguish_requests_from_the_receipt_lifetime ... ok
test runtime::work_transfer::import::tests::upload_rejects_wrong_owner_and_position_then_continues_at_the_same_offset ... ok
test runtime::work_transfer::archive::tests::archive_places_all_entries_at_once_and_never_overwrites ... ok
test runtime::work_transfer::archive::tests::archive_preserves_unknown_staging_content_and_rejects_unaccepted_placement ... ok
test runtime::work_transfer::tests::transfer_deadlines_keep_real_read_ownership_and_prioritize_session_expiry ... ok
test runtime::work_transfer::archive::tests::archive_revalidates_same_path_replacement_before_and_after_acceptance ... ok

test result: ok. 17 passed; 0 failed; 0 ignored; 0 measured; 967 filtered out; finished in 0.63s

$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && /home/asaomaro/.cargo/bin/cargo test --release --offline --locked -p sodashitsu-server --lib import_ws::
    Finished `release` profile [optimized] target(s) in 0.17s
     Running unittests src/lib.rs (target/release/build/sodashitsu-server/b710ea0e79bc4648/out/sodashitsu_server-b710ea0e79bc4648)

running 6 tests
test runtime::panes::hub::topology::tests::reports::import_ws::import_openssh_fixture_backend ... ignored, started by the isolated OpenSSH smoke
test runtime::panes::hub::topology::tests::reports::import_ws::real_upload_websocket_keeps_the_large_input_exception_method_specific ... ok
test runtime::panes::hub::topology::tests::reports::import_ws::real_upload_websocket_returns_only_the_receipt_after_an_uncertain_sync ... ok
test runtime::panes::hub::topology::tests::reports::import_ws::real_upload_websocket_does_not_publish_after_workspace_configuration_changes ... ok
test runtime::panes::hub::topology::tests::reports::import_ws::real_upload_websocket_reports_nothing_after_the_finished_owner_loses_its_connection ... ok
test runtime::panes::hub::topology::tests::reports::import_ws::real_upload_websocket_archives_both_engines_on_the_selected_project ... ok

test result: ok. 5 passed; 0 failed; 1 ignored; 0 measured; 978 filtered out; finished in 0.33s

$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && /home/asaomaro/.cargo/bin/cargo test --release --offline --locked -p sodashitsu-server --lib runtime::machines::proxy::websocket::tests
    Finished `release` profile [optimized] target(s) in 0.17s
     Running unittests src/lib.rs (target/release/build/sodashitsu-server/b710ea0e79bc4648/out/sodashitsu_server-b710ea0e79bc4648)

running 5 tests
test runtime::machines::proxy::websocket::tests::relay_delivers_a_ready_remote_response_between_refilled_local_errors ... ok
test runtime::machines::proxy::websocket::tests::websocket_peer_header_budget_applies_before_native_frames ... ok
test runtime::machines::proxy::websocket::tests::relayed_uploads_accept_only_valid_large_chunks ... ok
test runtime::machines::proxy::websocket::tests::automatic_pong_cannot_keep_a_blocked_socket_past_the_write_deadline ... ok
test runtime::machines::proxy::websocket::tests::browser_read_cannot_flush_output_after_the_shared_write_deadline ... ok

test result: ok. 5 passed; 0 failed; 0 ignored; 0 measured; 979 filtered out; finished in 0.43s

$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && /home/asaomaro/.cargo/bin/cargo test --release --offline --locked -p sodashitsu-server --lib actual_terminal_client_bridge_answers_the_live_pty
    Finished `release` profile [optimized] target(s) in 0.10s
     Running unittests src/lib.rs (target/release/build/sodashitsu-server/b710ea0e79bc4648/out/sodashitsu_server-b710ea0e79bc4648)

running 1 test
test runtime::bridge::service_tests::pane_questions::actual_terminal_client_bridge_answers_the_live_pty_through_the_normal_question_ws ... ok

test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 983 filtered out; finished in 0.21s

$ test -z "$(git -C /tmp/soda-native-live-external-omw5fkrr/worktree status --porcelain)"
smoke: pass (exit 0, 7 本)
```
