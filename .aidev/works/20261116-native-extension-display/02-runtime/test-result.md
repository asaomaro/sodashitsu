# 検証記録（runtime consumer実装中）

## T1 同期source
Hubの現在documentをSourceへ集約し、初期bindを実ControllerLinkで一度だけ行う。保存前にbound/期待Arcを検査し、保存後に同期Registry公開→document write→watchを行う。Registryとdocument write lockを同時に保持しない。with_currentは同じArcだけを認め、callback中read lockを保持する。Hostからdocument watchと管理前再publishを削除した。readLog/登録readは現在sourceを変更する入口を持たない。

新source4件を含む82 unique（server lib49/extension_controls7/extension_registrations10/extension_runtime6/panes6/topology4）passed / 0 failed / 0 skipped。test-threads=4で無関係なfixture間の負荷を制限し、各試験内の実並行性は維持。`t1-positive.txt`に実fixture build/全82/clippy server all-target all-feature -D warnings/root fmtのraw。Rust fixtureは`target/debug/soda-extension-fixture`を明示環境変数SODA_TEST_EXTENSION_BINで指定し、実Rust/Node/実認証/保存を使う。display Broker/HTTP/WSそのものはまだ実装しておらず、この結果で完成としない。

### 既存の保存・終了契約との競合を修正
初回の実退行検証で、停止中に受理済みdomain保存が完了すると、既に停止したControllerへのscope公開が失敗して正常終了がPersistenceになる不具合を捕捉した。`t1-initial-shutdown-failure.txt`が全raw。

```text
test runtime::tests::disconnected_workspace_create_and_shutdown_settle_child_domain_save_and_lease ... FAILED
called `Result::unwrap()` on an `Err` value: Persistence
test result: FAILED. 47 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out; finished in 10.17s
```

Source.publishが失敗したscope公開を許容するのは実Clients.status()==Stoppingのときだけで、受理済み保存後のdocument完了を反映する。Running/Faultは引き続き拒否。これは通常の終了所有で、旧readerや初回移行用の救済ではない。新単独testで3状態を確認し、既存の実IO保留/取消/終了/lease testもpass。修正だけ外す負対照でも同じ実testのFAILED/exit101を再確認した。

### その他の開発中の検証
初回compileで移動したsnapshot helperのmacro/visibility・新Sourceへ切り替える別moduleのfixture・test用UUID helperの指定を訂正した。旧watchを通知せず書き換え、Reloadで初めて公開させる試験は、撤去した内部経路だけを前提にするため削除。代わりにactual runのAuthorityを保持し、watchを誰も処理していなくても削除paneが即拒否されるsource試験を追加した。

既存registration fixtureでは初期maintenanceと競合したrejected status、およびqueued readの正規Busyを観測（`t1-initial-registration-failure.txt`/`t1-initial-owner-queue-failure.txt`）。単独の登録testは成功した。fixtureはBusy/read-onlyなら現在readを再確認し、登録mutationはterminal rejected+busy+effect noneを確認した場合だけ、別のknown IDで新しい試験操作を明示的に作る。3秒で有限、同ID/不明な結果を再送しない。他のrejectionは失敗させる。製品のmutation retry/認証/実effectを変えていない。

## T1 負対照
current Arc・一度だけのbinding・保存前のunbound拒否・同期Registry公開・Stopping時の受理済み完了の5保護を一箇所ずつ外し、実rebuild/指定FAILED/exit101を確認した。その間は他edit/build/reviewを停止し、各回finallyでexact bytes/SHA256復元した。rawは`t1-negative-*.txt`、指定testとSHAは`t1-negative-restoration.json`。最終source SHAと一致する。復元後に上記82/静的検査を実行した。

## 未結合の穴
actual display Broker/owner/view/Preferences/body/journal/HTTP-WSはT2〜T6。fixed renderer/served Vue/実SDK全display結合は03/04/親。正式外部起動確認とfresh finalはこの子のtest/reviewで行う。正式資源測定/他OSを受入済みとはしない。

## T2 実Broker/Portsと現在CRUD
実ScreenPortsをBrokerへ接続し、実Authority→期待Workspace→現在Source→Modelの順でownerを登録し、set/list/close/featuresを実Modelへ委譲する。sendのmethods/実recipient受付はT3で追加し、未実装の成功を返さない。現在rendererは登録0なので実数0。固定frame/HTTP/WSはまだ提供していない。script policyはModelの正規初期値falseで、現在設定IOへの接続はT4。script許可テストのpolicy変更は明示的なunit操作である。

Modelだけが本文/metadataを保持し、Brokerは現在Targetの有限indexと実RunContextだけを持つ。停止/scope/pane/TTLの回収とindex削除を同じModel lockで行い、通知は全guardを抜けてから送る。実transport直前のproviderは既に保持されたRegistryを再lockせず、current Source/version/owner/TTL/policyを検査してcallbackへ入る。周期pollは持たず、一つのworkerがSource変更/最短TTL/変更通知/停止だけを待ち、待機中にBrokerを強参照しない。

SourceのRegistry新/document旧の過渡期を公開中fenceで拒否するよう補った。実Registry guardを別threadで保持した公開試験でも、旧documentはまだ見えるがcallbackへは入れないことを確認した。正常なArc競合はworker再観測で扱い、誤って全体Faultへしない。T1の復元SHAはe93f228時点の証跡、今回のSource修正後のexact SHAはt2-negative-restoration.json。

Broker5件を追加し、現在87 unique（lib54/controls7/registrations10/runtime6/panes6/topology4）passed / 0 failed / 0 skipped。`t2-positive.txt`に実Rust fixture build/全87・auth-only minimal check・server clippy all-target/all-feature -D warnings・root fmtのraw。現在serviceがCRUDを提供するため実Rust/Node server peerも現在の広告を確認するよう更新し、NoServices専用controller peerは維持した。

5保護（公開中fence/current action/current index/idle wake/実Authority admission）を一箇所ずつ無効化し、実rebuild・指定FAILED/exit101・exact bytes/SHA256復元後に全positiveを実行した。raw `t2-negative-*.txt`、復元情報`t2-negative-restoration.json`。負対照でも実子を停止してから結果を検査する。idle試験は隔離workerのclock poll/強参照保持がない単独契約で、正式CPU/PSS測定をしたという意味ではない。

開発中はclosureのerror型注釈と試験から実ScreenPortsを使うためのcrate内visibilityを訂正した。実ConnectionGrantのscreen判定は従来のClientsに委譲し、固定trueや文字列screenによる許可は追加しない。未結合のT3以降/親の穴は維持する。

## T3: physical view lease / 実recipient queue / 最後の同期受付
- `t3-positive.txt`: server 98 unique（lib65/control7/registration10/runtime6/panes6/topology4）+ host controller lib45 = **143 unique PASS**。actual Rust/Node fixtureをbuildして使用。auth-only minimal、server all-target/all-feature clippy -D warnings、owned fmt checkもPASS。
- T3新增はserver11/host1。serverの実connection fixtureはtoken login/Clients.register/実NativeAuthorityを使う。policyの直接設定はservice unit境界で、disk Preferences/served Vue/frame実行は未受入。WS physical leaseだけ結び、wire consumerはT6へ残す。
- 実sendのprepared限定件数、64bit signed/unsignedの正確なdata_json、outer escaping容量、active込み16枠/256KiB、metadata公平交互、旧metadata/queued版の最終拒否、grant reset、Drop回収、subscription交換時のrate保持を確認。通常送信のtransport受付以後にbytesを遡及消去したとは扱わない。
- `t3-negative-restoration.json`の7保護を一箇所ずつ外して実rebuild/指定FAILED、毎回exact bytes/SHA復元後に全positiveをrebuild。負対照中の並行edit/build/reviewなし。

### 負対照 prepared-recipient
```text
test runtime::displays::view_api::tests::real_send_counts_only_prepared_queue_acceptance_and_preserves_exact_integer_json ... FAILED
test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 64 filtered out; finished in 0.01s
```

### 負対照 active-count
```text
test runtime::displays::view::tests::active_data_counts_towards_both_queue_count_and_encoded_bytes ... FAILED
test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 64 filtered out; finished in 0.00s
```

### 負対照 sent-credit
```text
test runtime::displays::view::tests::stale_closed_frames_never_remove_the_new_version_and_sent_credit_waits_for_ack ... FAILED
test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 64 filtered out; finished in 0.00s
```

### 負対照 final-current
```text
test runtime::displays::view_api::tests::metadata_changed_after_preparation_is_not_delivered_and_unsent_old_data_is_reclaimed ... FAILED
test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 64 filtered out; finished in 0.01s
```

### 負対照 final-grant
```text
test runtime::displays::view_api::tests::token_reset_rejects_the_old_lease_and_malformed_subscribe_cannot_replace_current_state ... FAILED
test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 64 filtered out; finished in 0.01s
```

### 負対照 physical-rate
```text
test runtime::displays::view_api::tests::subscription_replacement_does_not_reset_connection_action_rate_or_accept_old_frames ... FAILED
test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 64 filtered out; finished in 0.01s
```

### 負対照 registry-identity
```text
test controller::model::revision_tests::batch_bindings_hold_one_registry_and_reject_foreign_stale_and_changed_workspace ... FAILED
test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 44 filtered out; finished in 0.00s
```

## T4: 現在Preferences/所有IO/実policy公開
- `t4-positive.txt`: **112 unique PASS**（server lib79/control7/registration10/runtime6/panes6/topology4）。actual Rust/Node fixture build、auth-only minimal、server all-target/all-feature clippy -D warnings、owned fmt check PASS。Settings新增14試験。初回110とR1後111は別raw履歴に保持し最終uniqueへ加算しない。
- 起動時のstrict現在設定、missing read/no-op非書込/単一memory UUID、現行保存/通常再起動/no-op bytes-mode、unknown/invalid/unsafe拒否・非修復、同Context stable FD/current disk-target CAS、実grant/sourceのprepare後失効、queue8/観測abort、5秒超actual commit、policy offの同lock回収、実cleanup failureとapplied effect、public終了待機abort後のactual state leaseを検証。IOへfake成功/errorを注入せず、実syscall/actual grant/NativeAuthority/private filesを使用。
- T4 R1/R2は各must1件（blocking panic、期限後blocking panic）。修正前に実panicを発生させRunning/Fault不一致の指定FAILEDを確認。最後の修正はIO自身のunwind時結果保持と欠落結果Fault化で、正式cross/fresh reviewへ独立判断を引継ぐ。T4 taskcheckは上限2/2消化済み。PASSと記録したり別task IDで回数をリセットしたりしない。
- 最終負対照は**10ケース/独立保護9箇所**。Fault判定は即時/期限後を別々に確認。全件実rebuild/指定FAILED/exact bytes・SHA復元後に上記positiveを実rebuild。負対照中の他edit/build/reviewなし。

### 修正前 worker-panic
```text
running 1 test
test runtime::displays::settings::tests::actual_blocking_worker_panic_is_terminal_and_faults_the_server_before_further_admission ... FAILED

failures:

---- runtime::displays::settings::tests::actual_blocking_worker_panic_is_terminal_and_faults_the_server_before_further_admission stdout ----

thread 'tokio-rt-worker' (1736972) panicked at crates/server/src/runtime/displays/settings.rs:225:13:
private Preferences IO test panic
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace

thread 'runtime::displays::settings::tests::actual_blocking_worker_panic_is_terminal_and_faults_the_server_before_further_admission' (1736969) panicked at crates/server/src/runtime/displays/settings/tests.rs:713:5:
assertion `left == right` failed
  left: Running
 right: Fault


failures:
    runtime::displays::settings::tests::actual_blocking_worker_panic_is_terminal_and_faults_the_server_before_further_admission

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 77 filtered out; finished in 0.01s
```

### 修正前 late-worker-panic
```text
running 1 test
test runtime::displays::settings::tests::deadline_before_blocking_worker_panic_still_faults_server_and_retains_the_outcome ... FAILED

failures:

---- runtime::displays::settings::tests::deadline_before_blocking_worker_panic_still_faults_server_and_retains_the_outcome stdout ----

thread 'tokio-rt-worker' (1749891) panicked at crates/server/src/runtime/displays/settings.rs:225:13:
private Preferences IO test panic
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace

thread 'runtime::displays::settings::tests::deadline_before_blocking_worker_panic_still_faults_server_and_retains_the_outcome' (1749888) panicked at crates/server/src/runtime/displays/settings/tests.rs:748:5:
assertion `left == right` failed
  left: Running
 right: Fault


failures:
    runtime::displays::settings::tests::deadline_before_blocking_worker_panic_still_faults_server_and_retains_the_outcome

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 78 filtered out; finished in 5.02s
```

### 負対照 late-worker-panic
```text
test runtime::displays::settings::tests::deadline_before_blocking_worker_panic_still_faults_server_and_retains_the_outcome ... FAILED
test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 78 filtered out; finished in 5.01s
```

### 負対照 worker-panic
```text
test runtime::displays::settings::tests::actual_blocking_worker_panic_is_terminal_and_faults_the_server_before_further_admission ... FAILED
test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 78 filtered out; finished in 0.01s
```

### 負対照 strict-version
```text
test runtime::displays::settings::tests::strict_document_rejects_duplicate_unknown_old_shape_invalid_uuid_and_non_boolean ... FAILED
test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 78 filtered out; finished in 0.00s
```

### 負対照 no-init
```text
test runtime::displays::settings::tests::missing_read_and_noop_keep_one_memory_version_without_creating_a_file ... FAILED
test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 78 filtered out; finished in 0.01s
```

### 負対照 commit-grant
```text
test runtime::displays::settings::tests::actual_grant_and_source_are_rechecked_after_prepare_before_commit ... FAILED
test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 78 filtered out; finished in 0.02s
```

### 負対照 commit-disk
```text
test runtime::displays::settings::tests::disk_target_is_rechecked_after_prepare_and_external_replacement_is_preserved ... FAILED
test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 78 filtered out; finished in 0.01s
```

### 負対照 policy-view-reclaim
```text
test runtime::displays::settings::tests::policy_off_reclaims_script_targets_frames_and_queues_in_the_same_model_publication ... FAILED
test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 78 filtered out; finished in 2.02s
```

### 負対照 cleanup-report
```text
test runtime::displays::settings::tests::actual_cleanup_failure_retains_applied_effect_and_does_not_claim_clean_shutdown ... FAILED
test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 78 filtered out; finished in 0.01s
```

### 負対照 single-link
```text
test runtime::displays::settings::tests::invalid_unsafe_and_unknown_preferences_refuse_startup_without_repair ... FAILED
test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 78 filtered out; finished in 0.02s
```

### 負対照 commit-source
```text
test runtime::displays::settings::tests::actual_grant_and_source_are_rechecked_after_prepare_before_commit ... FAILED
test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 78 filtered out; finished in 0.23s
```

## T5: 実画面HTTP/body/現在操作journal
- `t5-positive.txt`: **174 unique PASS**（server lib95/control7/registration10/runtime6/panes6/topology4 =128、host controller lib46）。actual Rust/Node fixture build、auth-only minimal、server all-target/all-feature clippy -D warnings、host controller/test-support all-target clippy -D warnings、owned fmt check PASS。
- 新規はserver16（HTTP/service12＋journal4）/host1。HTTP実Server/認証login/current Clients lease/NativeAuthority、2MB以内raw UTF8・固定header・ready前本文、actionだけprepared/rate、global4/connection2/16KiB chunk/actual Drop、Source/版/lease/subscription/policy失効、同session known ID/完全intent/no replay、readのみの結果再取得、32record/pending非evict/実終端5分、guard内実mailbox受付→外notifyを確認。
- actionだけ16KiBをbody収集前grantで許可し、native action data8KiBを別検査。未送信bodyのraw TCPでも不正grantが直ちに401となることを確認。通常8KiBと登録edit128KiBは既存退行で保持。固定frame/served Vue/実WS購読は未受入、T6/03/04/親へ引継ぎ。
- 初回fixtureのprovider未指定/不正なSecret型/0件filterは受入数に含めない。current private fixtureを正しく直し、正式runで実件数を確認した。
- 11保護を各一箇所だけ外し、指定test実rebuild/FAILEDを確認。毎回exact bytes/SHA復元後に正式positiveをrebuild。負対照中の他edit/build/reviewなし。driverのindent substring重複はmutation前assertで停止し、unique anchorに限定して最後の2件を続行した。前9件は同一source SHAで保持。

### 負対照 prepared-action
```text
test runtime::displays::api_tests::http_action_requires_prepared_target_and_enqueues_once_without_claiming_child_execution ... FAILED
test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 94 filtered out; finished in 2.10s
```

### 負対照 global-body-budget
```text
test runtime::displays::api_tests::body_limits_include_active_streams_and_reclaim_only_on_actual_body_drop_after_version_invalidation ... FAILED
test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 94 filtered out; finished in 2.03s
```

### 負対照 connection-body-budget
```text
test runtime::displays::api_tests::body_limits_include_active_streams_and_reclaim_only_on_actual_body_drop_after_version_invalidation ... FAILED
test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 94 filtered out; finished in 2.02s
```

### 負対照 chunk-source
```text
test runtime::displays::api_tests::body_chunks_reject_lease_drop_source_change_and_unsubscribe_before_more_author_bytes ... FAILED
test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 94 filtered out; finished in 4.05s
```

### 負対照 pre-body-grant
```text
test runtime::displays::api_tests::action_large_body_grant_is_rejected_before_an_unprovided_body_can_be_collected ... FAILED
test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 94 filtered out; finished in 1.01s
```

### 負対照 known-id
```text
test runtime::displays::journal::tests::known_id_is_never_rebound_or_replayed_and_other_session_or_domain_cannot_read_it ... FAILED
test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 94 filtered out; finished in 0.00s
```

### 負対照 same-session-result
```text
test runtime::displays::api_tests::operation_results_are_bound_to_the_actual_authenticated_session_after_token_rotation ... FAILED
test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 94 filtered out; finished in 0.07s
```

### 負対照 pending-no-evict
```text
test runtime::displays::journal::tests::pending_and_interrupted_intents_are_not_evicted_when_capacity_is_exhausted ... FAILED
test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 94 filtered out; finished in 0.00s
```

### 負対照 terminal-retention
```text
test runtime::displays::journal::tests::terminal_expiry_is_five_minutes_and_result_reads_do_not_extend_it ... FAILED
test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 94 filtered out; finished in 0.00s
```

### 負対照 actual-terminal-time
```text
test runtime::displays::journal::completion_tests::settings_retention_uses_actual_completion_and_observations_never_move_the_terminal_time ... FAILED
test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 94 filtered out; finished in 0.03s
```

### 負対照 deferred-notify
```text
test controller::pump::scope_send_tests::deferred_owned_mailbox_admission_never_notifies_inside_the_current_guard ... FAILED
test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 45 filtered out; finished in 0.00s
```

## T6: 実WS購読/配送/ACK/physical lease所有
- `t6-positive.txt`: **201 unique PASS**（server lib106/control7/registration10/runtime6/panes6/runtime7/terminal_stream9/topology4 =155、host controller lib46）。actual Rust/Node fixture build、auth-only minimal、server all-target/all-feature clippy -D warnings、host controller/test-support all-target clippy -D warnings、owned fmt check PASS。
- 新規はserver11（actual WS9、prepared64容量1、実同期受付時deadline再基準1）。duplicate native JSON拒否、actual welcome/connection→subscribe/metadata/ready/data_json/ACK、旧subscription＋新message IDのACK拒否、旧closed/新version維持、3秒未ACK1013/Slot回収、auth失効とlive body、64frame RPC rate、idle watch wake、PTYとdisplayの独立ACK窓を確認。node authorの処理完了/served Vue/frame実行の受入とは扱わない。
- 初回のlib用filterをintegrationにも渡した0件実行は受入へ数えず、runtime7/terminal_stream9をfilter無しで流した。formal current runでも全件を実行。Host readyと実context公開のfixture raceは有限のread-only待機へ修正し、その後全9実WSがPASS。
- 8保護を一箇所ずつ外して実rebuild/指定FAILED、exact bytes/SHA復元後に正式positiveをrebuild。preparedの試験期待は実装定数でなく仕様値64。負対照中の並行edit/build/reviewなし。

### 負対照 frame-rate
```text
test runtime::displays::ws_tests::sixty_four_frame_declarations_do_not_hit_the_generic_twenty_rpc_rate ... FAILED
test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 105 filtered out; finished in 2.07s
```

### 負対照 ack-timeout
```text
test runtime::displays::ws_tests::no_ack_on_actual_ws_closes_with_1013_and_reclaims_the_physical_view ... FAILED
test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 105 filtered out; finished in 9.02s
```

### 負対照 acceptance-deadline
```text
test runtime::displays::view_api::tests::ack_deadline_is_rebased_at_actual_synchronous_transport_acceptance ... FAILED
test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 105 filtered out; finished in 2.04s
```

### 負対照 subscription-ack
```text
test runtime::displays::ws_tests::actual_ws_replacing_subscription_rejects_old_ready_and_old_ack_cannot_unlock_a_new_flight ... FAILED
test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 105 filtered out; finished in 2.05s
```

### 負対照 physical-view-drop
```text
test runtime::displays::ws_tests::no_ack_on_actual_ws_closes_with_1013_and_reclaims_the_physical_view ... FAILED
test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 105 filtered out; finished in 7.02s
```

### 負対照 prepared-budget
```text
test runtime::displays::view::tests::prepared_frame_capacity_is_sixty_four_and_replacing_a_version_does_not_spend_an_extra_slot ... FAILED
test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 105 filtered out; finished in 0.00s
```

### 負対照 idle-wake
```text
test runtime::displays::ws_tests::an_idle_actual_ws_is_woken_by_author_data_without_any_client_ping_or_ack_in_flight ... FAILED
test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 105 filtered out; finished in 7.11s
```

### 負対照 raw-duplicate
```text
test runtime::displays::ws_tests::raw_nested_duplicate_ws_fields_are_rejected_instead_of_being_normalized ... FAILED
test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 105 filtered out; finished in 5.02s
```

## cross R1修正 / R2
- bodyの受付subscription固定を追加。`cross-before-fix-subscription-body.txt`は実修正前の指定FAILED、`cross-negative-subscription-body.txt`は新guardだけを無効化して実rebuildした指定FAILED。`cross-subscription-body-restoration.json`でexact bytes/SHA復元を記録した。
- `cross-positive.txt`: current server **156 unique PASS**（lib107/control7/registration10/runtime6/panes6/runtime7/terminal_stream9/topology4）とminimal/clippy/fmt。Host側productは551c1c2から不変更のため、T6のhost46/static証跡を再利用し、最終範囲は**202 unique**（同じtestの再実行を加算しない）。
- cross R2はCHECK: ok/FINDINGS: 0。T4の即時/期限後panic修正の実結果保管→Ticket→journal/transport終了所有も現在codeで横断点検した。タスク点検で残した独立判断の穴をここで閉じ、正式fresh reviewも別contextで行う。

### cross-before-fix-subscription-body
```text
running 1 test
test runtime::displays::api_tests::old_http_body_never_rebinds_to_a_replacement_subscription_or_unsubscribe_then_resubscribe ... FAILED

failures:

---- runtime::displays::api_tests::old_http_body_never_rebinds_to_a_replacement_subscription_or_unsubscribe_then_resubscribe stdout ----

thread 'runtime::displays::api_tests::old_http_body_never_rebinds_to_a_replacement_subscription_or_unsubscribe_then_resubscribe' (1949206) panicked at crates/server/src/runtime/displays/api_tests.rs:734:9:
unsubscribe=false
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    runtime::displays::api_tests::old_http_body_never_rebinds_to_a_replacement_subscription_or_unsubscribe_then_resubscribe

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 106 filtered out; finished in 2.02s
```

### cross-negative-subscription-body
```text
running 1 test
test runtime::displays::api_tests::old_http_body_never_rebinds_to_a_replacement_subscription_or_unsubscribe_then_resubscribe ... FAILED

failures:

---- runtime::displays::api_tests::old_http_body_never_rebinds_to_a_replacement_subscription_or_unsubscribe_then_resubscribe stdout ----

thread 'runtime::displays::api_tests::old_http_body_never_rebinds_to_a_replacement_subscription_or_unsubscribe_then_resubscribe' (1953258) panicked at crates/server/src/runtime/displays/api_tests.rs:734:9:
unsubscribe=false
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    runtime::displays::api_tests::old_http_body_never_rebinds_to_a_replacement_subscription_or_unsubscribe_then_resubscribe

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 106 filtered out; finished in 2.02s
```

## 正式test工程: 本子の受入範囲
この子は親のACを単独service/現実のIO・transport接点まで確認する。親のチェックボックスは更新せず、renderer/served Vue/full SDK結合の受入を代弁しない。

| AC | 本子で確認した範囲 | 証拠 / 親へ残す範囲 |
|---|---|---|
| AC1 | current set/list/close/features/sendとlimits・metadata/本文の対応 | T2〜T6、最終server156/host46。実Rust/Node作者→frame/Vueの全結合は親 |
| AC2 | 実Authority/期待Workspace/現在Source/Model owner/Target/grantの同期guardと越権拒否 | T1/T2の実scope・T3〜T6/crossのview/HTTP/WS。project全結合も親で確認 |
| AC3 | backend二条件/既定false/現在Preferences保存復元・strict拒否/実解除 | T4/T5/T6の実IOとprivate actual server。非script無害化/隔離frame/browser制限は03/04 |
| AC5 | TTL/owner/pane/scope/policy/接続・subscription世代、accepted IO/取消/late commit/cleanup/panicとactual Drop | T1〜T6/cross。結果に実effect/cleanupを保持、mutation replayなし |
| AC6 | run/face/count/bytes/rate/depth/queue/ACK/body/journal/waitの有限化と非本文診断 | typed core継承＋各task負対照、current実Reader/Sink/lease。作者JSのOS hard CPU/heapは保証しない |
| AC7 | 202 unique（current server156＋不変更host46）/minimal/static/各taskcheck/cross/負対照 | committed外部smokeとfresh finalをこの工程後半で記録。SDK+実browser/他OS/正式資源は未受入 |

## 失敗の証跡（正式test工程）
この正式testラウンドでは失敗が発生していない。coding/taskcheck/cross中の実失敗は上のraw出力と独立指摘履歴に保存し、greenへ書き換えない。

## 未検証の穴（skip / 環境不足）
- 親の03-renderer/04-uiが所有する固定page/CSP/MessageChannel/Marked→DOMPurify/作者script/navigation/focus/キー・paste/IME/配置と、実served Vue全操作は未実装・未受入。
- 本子のHTTP logical lease fixtureは実認証/Clientsであり、実WSプロトコルはT6の別fixtureで確認した。実Rust/Node SDK作者からこれらの新serviceを呼ぶ全結合とframe受信/操作は親で閉じる。
- CLI display/pane.sock/TUIと高度配置/float/D&D、artifact/app/task/desktop/media routingは親native T7/T8/T9/T10/T13へ残る。
- Linux隔離state/実Native子/loopbackで確認。他OS実機、正式PSS/RSS/Private Bytes/CPU/latency/配布・通常更新はnative T11であり、今回受入済みとしない。
- 恒久smokeの新display入口は、固定asset/served Vueが揃う04/親の結合段階で追加する（親tasksの凍結境界）。本子はcommitted独立targetの現在HTTP/WS実serverとcontrollerを3入口で起動確認し、既存21本のconfigを恒久的に減らさない。

## 起動確認（smoke）
- committed外部worktree `e82c53766d0ddc4d7c6adb090a488f6e81a52c80`、独立targetで3入口 **GO**。releaseでdisplay service/実HTTP-WS 58件、既存runtime/PTY 16件と実Rust/Node controller起動を確認。既存202 uniqueに重複加算しない。
- `external-smoke-env.json`: external clean=true、configは21入口の元bytesへexact復元（SHA256 `169880a85d393020b5ee6a7139f006a8c6b7481fdb670e2092952d891cc4d71c`）。aidev smokeの記録は親workへ刻まれた。全21入口を今回再実行したとは扱わない。

```text
smoke: 20261116-native-extension-display/02-runtime
note: 起動確認は work 全体の性質なので、記録は親 20261116-native-extension-display に刻みます
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && /home/asaomaro/.cargo/bin/cargo test --release --locked --quiet -p sodashitsu-server --features test-support --lib runtime::displays -- --test-threads=4

running 58 tests
..........................................................
test result: ok. 58 passed; 0 failed; 0 ignored; 0 measured; 49 filtered out; finished in 21.47s

$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && /home/asaomaro/.cargo/bin/cargo test --release --locked --quiet -p sodashitsu-server --features test-support --test runtime --test terminal_stream -- --test-threads=4

running 7 tests
.......
test result: ok. 7 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.08s


running 9 tests
.........
test result: ok. 9 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 6.60s

$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && ./scripts/smoke --controller
controller smoke: 2 explicit runtimes; hello, panes, features, errors, restart, screen-only disable and shutdown passed
smoke: pass (exit 0, 3 本)
```
