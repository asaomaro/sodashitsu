# テスト結果: actual readonly inspection runtime

## T1
- `cargo test -p sodashitsu-server --lib inspection`:6 unique pass（t1-positive.log）、fmt pass。actual AuthService/Source/StateFilesの別owner/runtime/失効/停止/PJ ABA/無関係publication、非更新owner照合の実memo時刻/expiry/logout/reset/accepted shutdownを確認。
- t1-negative.log:6 logical guard negativesはactual compile/named FAILED/exact bytes+SHA復元。owner一致、PJ binding gate、非更新、expiry、closing、個別owner照合。filtered/repeated実行は6へ重複加算しない。fixtureの認証はactorの実initialize/token/loginで作り、架空grantや実資格情報は使わない。bridgeが非Deserializeであることはprivate field/実constructor/serde未実装の直接読解で確認し、private module visibilityのエラーをcompile-fail証明として数えない。
- このT1時点ではT2/T3は未実施だった。最終状態は下記の受入表を参照。served Vueは03-ui/親へ残す。

## T2（taskcheck R2通過）
- `cargo test -p sodashitsu-server --lib runtime::work`:27 unique pass、warning無し（t2-positive.log）。T1 auth3/bridge3の関連6 pass、auth単独featureのcargo check/fmt pass（各t2-*.log）。計33 unique、同じtestの反復は加算しない。
- t2-negative.log:13 actual compiled/named FAILED mutation variants、exact bytes/SHA全復元。11 logical policies（expiry lifecycleの3箇所を1policyとする）。same-runtime preflight、final Source gate、global/owner count・global bytes、inactive row課金、actual worker namespace lease、期限の掃除/inspect採用/read公開、closed observerの非採用、admission失敗時の既存保持、worker fault通知。timeoutだけの失敗/compile error/survivorを加算していない。
- private実AuthService/Source/StateFiles/Core/FSでactual body/resource、owner/runtime/ABA/無関係publication、refresh/同owner退避/他owner保持、count/byte/TTL、public書込Document quota非消費、one IO/queue4・pending abort、worker cancel/observer deadline/取消されたshutdown待ち、IO後の失効/Source変更/期限/observer abort、inactive rowが実参照settlementまで課金されること、worker panic/owner abortを検証。
- owner abort時は他managerもfaultで停止するため総Arc数のbaseline差だけでは証明にならない。初回のtest仮定失敗はt2-arc-assumption.log。公開所有者を全て外し、実StateFiles::openがStateInUseのまま、worker解放後にWeakが消える実namespace検査へ補強。通常observer cancelではactual workerの追加leaseも直接確認。gate senderのdrop/disconnectもblocking waitを解放するため、assert失敗時に取り残さない。
- observer after-IO testはshutdownで誤採用を隠さないよう、別ownerの後続要求が完了してから元owner row無しを検査する。admission失敗の原子性も同ownerの既存rowが残り読める実fixtureで確認。
- 最初のtestコードのmatch区切りcompile errorはt2-initial.logに保持し負対照へ加算しない。HTTP/Shared必須startstop/外部smokeはT3、served Vueは03-ui/親へ残す。

- T2 R1の最終guard修正: t2-final-guard-before.logはactual auth/Source検査後、実records lock待ち中のhard deadline（inspect/read）・inspect TTL・logoutの4 named FAILED。t2-final-guard-negative.logは最終guardのpublication_liveだけを除いた同じ4 compiled named FAILED、timeout-only無し、exact bytes/SHA復元。結果準備前とguard内の両方でactual caller/status/stop/deadline/TTL/observerを共通検査する。通常testは27 unique、関連6を含め33 unique。最終guard追加は1 logical policy/4 variants、既存と合計12 logical policies/17 variants。

## T3（taskcheck R1通過）
- actual Server/HTTP/private rootsの10 unique pass（t3-http-positive.log）。実cookie/owner、候補metadataとrule/skill/resource本文、strict shape/duplicate/path/content type、16KiB body、method/unknown namespace、Host/Origin/query、work固定errorのsanitize、logout、通常restart後old catalogue拒否と新ID、cancelされたHTTPでもactual IO settlementまでserver stop/namespaceを保持することを確認。
- t3-negative.log: 5 compiled named unit failures（namespace auth先行、body budget、content type、work error sanitize、実IO shutdown join）と、actual sodaを再buildした2 process assertion failures（startup CODEX_HOME/CLAUDE_CONFIG_DIR）。全exact bytes/SHA復元。7 variants/6 logical policies（startupの2設定を1policy）、timeout-only/compile failures無し。
- 恒久 `scripts/smoke --work-inspection` を追加。Core、非更新auth ownerと内部bridge、runtime、actual HTTP、独立private binaryの通常起動/認証/actual WSのPJ設定/固定source/本文/resource/invalid/通常restart/fresh ID/shutdownを実行する。HOME/PATH/cwd/state/PJ/config/portはprivate、tokenは実initialize/loginの結果だけで出力しない。Vue/CLI/operator/machineへの結線はこの子では未検証。
- process smoke初回のtest仮定失敗はt3-binary-assumption.log: 一度書き換えたSKILL.mdの内容だけ戻してもReadTicketの実metadata版は戻らず、従来catalogueのreadを拒否する正しい挙動だった。manual inspectでactual新catalogueを取得する試験へ修正し、t3-binary-positive.logでpass。本体に救済/互換処理は追加しない。

- T3全体回帰の初回は333 pass/2 fail（t3-server-lib-before.log）。既存の保存失敗/CAS fault時に、追加work ownerが外部Clients::Faultを自身の終了失敗へ読み替え、server.shutdownのPersistenceをShutdownIncompleteへ変えた。実poolをjoinした後の自身のworker failureだけをownerのfailureに保持し、外部faultは既存transportのPersistence判定へ返す修正を行う。

- 上記全体回帰修正後のserver libは336 unique pass（t3-server-lib-positive.log）。外部faultのsettled ownerはOk、自身のworker Internalはjoin済みfailureとして保持。t3-fault-negative.logはこの2判定を個別に壊した2 compiled named failures/exact復元。T3合計7 logical policies/9 variants（unit7/binary2）。T1/T2/T3 runtime対象は44 unique、そのうちwork28/HTTP10/bridge3/auth3、336には既存server回帰を含み重複加算しない。

- mutation全復元後のwork28とactual debug binary再build/process smokeもpass（t3-work-restored.log/t3-binary-restored.log）、fmt/sh syntax/Python compile pass。HTTP fixtureのadminはprivate root注入。production binaryのadminは固定 `/etc/codex/skills` なのでprocess smokeはその非存在を起動前にlexistsで検査し、実インストールがあれば走査前にfailする。任意admin rootをproductに追加しない。現在環境は非存在、正式外部smokeでも同じ前提を検査する。

## 最終検証と受け入れ基準（runtime slice）
- server lib:336 unique pass、Core:46 unit+1 compile-fail pass、関連workspace-files Core:16 pass。重複除外399 unique（runtime本体44、依存Core63、他server回帰292）。同じtestのdebug/release反復は加算しない。actual binary smokeもpass。runtimeの負対照合計25 logical policies/32 variants（unit30/binary2）、全exact復元。fmt/auth feature/sh syntax/Python compile pass。
- AC1: runtime範囲pass — actual cookie/current PJ/owner、別owner/runtime/失効、Source PJ ABA/物理置換と無関係publication、最終guard待ち中の期限/TTL/logoutを検証。UIでの採用は未検証。
- AC2: runtime範囲pass — Core既存fixtureとprivate rootsでbounded metadata/body、固定sourceだけを接続。caller指定root/公開write Document経由無し。system admin実インストールはprocess smoke起動前に拒否、HTTPはprivate admin。
- AC3: runtime範囲pass — Codex/Claude/規約/skill/literal resourceのactual bytes/hash、metadata/body分離、変更検出。収集/readはCore読取だけ、実行/拡張評価経路を持たない。
- AC4: runtime範囲pass — finite records/bytes/owner、active1/queue4/deadline/TTL、observer取消と実settlement/lease/stop/fault、既存server回帰。正式性能/他OSは上位へ。
- AC5: runtime範囲pass — strict current POST/DTO/finitebody/Host/Origin/query/auth先行、work固定error/no-store/sanitize、actual失効cleanup。旧版reader/互換grant/初回移行は無し。
- AC7: test/coding範囲pass — taskchecks/cross、compiled negatives/exact restore、独立committed target恒久smoke。fresh final R1もCHECK ok/FINDINGS 0で通過。
- AC6/AC-I1〜I5: この子の範囲外。03-ui/親でactual served DOM/keyboard/focus/IME/PTY/late処理を受入する。operator/machine/CLI/desktop/残機能や全Rust化の完了とはしない。

## 起動確認（smoke）
committed HEAD `21a35e45479107b31e2e78181ffb5439a572bd39`、作業フォルダ外 `/tmp/soda-native-live-external-omw5fkrr/worktree` の独立release target。恒久 `./scripts/smoke --work-inspection` と関連workspace-files lib、計107 unique+actual binary pass。rootの27本configは一時的に本sliceの外部2本にして `aidev smoke` を実行後、exact bytes/SHA `0bfcfe84e0adb6292d7235a70a8eab557dfdd439d5c0900e813e346a41b3e8d3` に復元。external tracked clean、環境とhashはexternal-runtime-env.json、生出力はexternal-runtime-smoke.log。

```text
smoke: 20261117-native-work-inspection/02-runtime
note: 起動確認は work 全体の性質なので、記録は親 20261117-native-work-inspection に刻みます
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && ./scripts/smoke --work-inspection

running 46 tests
..............................................
test result: ok. 46 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.83s


running 1 test
.
test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.10s


running 3 tests
...
test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 333 filtered out; finished in 0.00s


running 3 tests
...
test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 333 filtered out; finished in 0.01s


running 28 tests
............................
test result: ok. 28 passed; 0 failed; 0 ignored; 0 measured; 308 filtered out; finished in 0.51s


running 10 tests
..........
test result: ok. 10 passed; 0 failed; 0 ignored; 0 measured; 326 filtered out; finished in 0.10s

native work inspection process smoke passed: actual session/WS PJ, fixed private sources, metadata/read/resource, fixed errors, normal restart, fresh IDs and joined shutdown
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && /home/asaomaro/.cargo/bin/cargo test --release --locked -p sodashitsu-workspace-files --lib
    Finished `release` profile [optimized] target(s) in 0.05s
     Running unittests src/lib.rs (target/release/build/sodashitsu-workspace-files/2bbac72e2f442783/out/sodashitsu_workspace_files-2bbac72e2f442783)

running 16 tests
test fs::tests::elapsed_soft_cutoff_returns_verified_partial_results ... ok
test fs::tests::literal_name_and_text_search_obey_case_line_and_utf8_snippet ... ok
test fs::tests::configured_git_root_and_relative_directory_links_are_rejected ... ok
test fs::tests::listing_reports_skips_and_orders_native_literal_entries ... ok
test fs::tests::metadata_scan_stops_at_soft_cutoff_before_spending_verification_budget ... ok
test fs::tests::read_rejects_invalid_utf8_nul_excess_bytes_links_and_fifo ... ok
test fs::tests::root_replacement_invalidates_read_list_and_search ... ok
test fs::write::tests::current_predicate_rejection_preserves_original_bytes_and_mode ... ok
test fs::tests::stable_read_keeps_bom_crlf_empty_text_and_original_metadata ... ok
test fs::write::tests::cleanup_failure_is_not_confused_with_absent_replacement ... ok
test fs::write::tests::special_mode_is_readable_but_never_a_writable_ticket ... ok
test fs::tests::text_search_skips_binary_large_dependency_and_management_entries ... ok
test fs::write::tests::actual_replace_preserves_mode_and_reports_real_effect ... ok
test fs::write::tests::final_file_recheck_rejects_a_change_after_temp_preparation ... ok
test fs::write::tests::external_content_change_and_same_content_inode_replacement_never_overwrite ... ok
test fs::tests::search_result_and_depth_limits_are_explicit ... ok

test result: ok. 16 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.03s

smoke: pass (exit 0, 2 本)
```

## 失敗の証跡
T1/T2/T3の各mutation・初回の仮定失敗・CAS回帰の生出力は上記t1/t2/t3-*.logに無改変で保持。CAS回帰の該当出力（修正前）は次の通り。
```text
failures:

---- runtime::panes::hub::topology::tests::failed_add_save_reaps_spawn_without_publishing_candidate stdout ----

thread 'runtime::panes::hub::topology::tests::failed_add_save_reaps_spawn_without_publishing_candidate' (3729049) panicked at crates/server/src/runtime/panes/topology.rs:456:9:
assertion `left == right` failed
  left: Err(ShutdownIncomplete)
 right: Err(Persistence)

---- runtime::panes::hub::topology::tests::failed_close_save_does_not_publish_deleted_structure stdout ----

thread 'runtime::panes::hub::topology::tests::failed_close_save_does_not_publish_deleted_structure' (3729075) panicked at crates/server/src/runtime/panes/topology.rs:516:9:
assertion `left == right` failed
  left: Err(ShutdownIncomplete)
 right: Err(Persistence)


failures:
    runtime::panes::hub::topology::tests::failed_add_save_reaps_spawn_without_publishing_candidate
    runtime::panes::hub::topology::tests::failed_close_save_does_not_publish_deleted_structure

test result: FAILED. 333 passed; 2 failed; 0 ignored; 0 measured; 0 filtered out; finished in 19.05s

```

## 未検証の穴（skip / 環境不足）
自動testのskip0。served Vue/実DOMと親family結合は03-ui/親へ。対象外のoperator/agent/session/machine/CLI/TUI/desktop、他OS正式受入/正式性能/配布更新は上位未完了。real HOME/資格情報/稼働server/PTY/固定参照はテストしない。system Codex admin実インストールがある環境のprivate binary smokeは隔離できないため起動前fail（現在環境は不在で実施済）、HTTP側ではprivate adminを検証する。
