# 検証 — 固定Bの規約とスキル

## T1

既存スキャナのRust47件とdoc test1件、固定範囲の本文・リンク・置換を直接観測する追加確認が通過。固定範囲を通常の祖先探索へ戻すと、親技能が候補に混ざり次の失敗になった。復元後cmpで一致を確認した。

```text
   Compiling sodashitsu-work-inspection v0.1.0 (/workspaces/sodashiitsu-rust/crates/work-inspection)
warning: function `fixed_project` is never used
   --> crates/work-inspection/src/sources.rs:195:15
    |
195 | pub(crate) fn fixed_project(project: &ProjectSpec, kind: Kind) -> Result<Plans> {
    |               ^^^^^^^^^^^^^
    |
    = note: `#[warn(dead_code)]` (part of `#[warn(unused)]`) on by default

warning: `sodashitsu-work-inspection` (lib test) generated 1 warning
    Finished `test` profile [unoptimized + debuginfo] target(s) in 2.40s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-work-inspection/64e090a5a8f3309f/out/sodashitsu_work_inspection-64e090a5a8f3309f)

running 1 test
test catalogue::tests::fixed_project_excludes_parent_and_configured_sources_without_changing_normal_discovery ... FAILED

failures:

---- catalogue::tests::fixed_project_excludes_parent_and_configured_sources_without_changing_normal_discovery stdout ----

thread 'tokio-rt-worker' (2367156) panicked at crates/work-inspection/src/catalogue/tests.rs:753:13:
fixed project has exactly one skill
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace

thread 'catalogue::tests::fixed_project_excludes_parent_and_configured_sources_without_changing_normal_discovery' (2367155) panicked at crates/work-inspection/src/catalogue/tests.rs:61:18:
owned operation: Finished(Err)


failures:
    catalogue::tests::fixed_project_excludes_parent_and_configured_sources_without_changing_normal_discovery

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 46 filtered out; finished in 0.01s

error: test failed, to rerun pass `-p sodashitsu-work-inspection --lib`
```

## T2

Bの専用HTTPと保持・相関のRust5件、ワイヤの2件が通過した。仮想時計、個別/全体の枠、Bでの差替え、同じBの実処理が終結するまでの枠を検証した。独立点検後、実HTTPでエンコード後の旧List/Read、固定ルート消失と置換と復元、実ルート検証中の取消しも確認した。以下の負例は該当する判断だけを弱めた出力。復元後cmpで一致し、同じBの5件が通過した。

```text
   Compiling sodashitsu-server v0.1.0 (/workspaces/sodashiitsu-rust/crates/server)
warning: unused variable: `bytes`
   --> crates/server/src/runtime/tasks/operator/machine/project_skill.rs:190:17
    |
190 |     let (count, bytes) = retained.fold((1, bytes), |(count, total), entry| {
    |                 ^^^^^ help: if this is intentional, prefix it with an underscore: `_bytes`
    |
    = note: `#[warn(unused_variables)]` (part of `#[warn(unused)]`) on by default

warning: `sodashitsu-server` (lib test) generated 1 warning (run `cargo fix --lib -p sodashitsu-server --tests` to apply 1 suggestion)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 1m 10s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-server/0b27f09972bd8ab8/out/sodashitsu_server-0b27f09972bd8ab8)

running 5 tests
test runtime::tasks::operator::machine::project_skill::tests::catalogue_byte_and_count_budgets_are_independent ... FAILED
test runtime::tasks::hub_tests::operator_skill::operator_project_skill_keeps_one_current_catalogue_through_publication ... FAILED
test runtime::tasks::hub_tests::operator_skill::operator_project_skill_failed_capacity_admission_preserves_the_previous_catalogue ... FAILED
test runtime::bridge::service_tests::operator_skill::operator_project_skill_bridge_has_dedicated_scope_and_typed_results ... ok
test runtime::tasks::hub_tests::operator_skill::operator_project_skill_shares_physical_io_through_cancellation_and_timeout ... ok

failures:

---- runtime::tasks::operator::machine::project_skill::tests::catalogue_byte_and_count_budgets_are_independent stdout ----

thread 'runtime::tasks::operator::machine::project_skill::tests::catalogue_byte_and_count_budgets_are_independent' (2402608) panicked at crates/server/src/runtime/tasks/operator/machine/project_skill.rs:258:9:
assertion `left == right` failed
  left: Ok(())
 right: Err(Busy)
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace

---- runtime::tasks::hub_tests::operator_skill::operator_project_skill_keeps_one_current_catalogue_through_publication stdout ----

thread 'runtime::tasks::hub_tests::operator_skill::operator_project_skill_keeps_one_current_catalogue_through_publication' (2402606) panicked at crates/server/src/runtime/tasks/hub_tests/operator_skill.rs:111:5:
assertion `left == right` failed
  left: Ok(())
 right: Err(NotFound)

---- runtime::tasks::hub_tests::operator_skill::operator_project_skill_failed_capacity_admission_preserves_the_previous_catalogue stdout ----

thread 'runtime::tasks::hub_tests::operator_skill::operator_project_skill_failed_capacity_admission_preserves_the_previous_catalogue' (2402605) panicked at crates/server/src/runtime/tasks/hub_tests/operator_skill.rs:209:5:
assertion `left == right` failed
  left: None
 right: Some(Busy)


failures:
    runtime::tasks::hub_tests::operator_skill::operator_project_skill_failed_capacity_admission_preserves_the_previous_catalogue
    runtime::tasks::hub_tests::operator_skill::operator_project_skill_keeps_one_current_catalogue_through_publication
    runtime::tasks::operator::machine::project_skill::tests::catalogue_byte_and_count_budgets_are_independent

test result: FAILED. 2 passed; 3 failed; 0 ignored; 0 measured; 854 filtered out; finished in 4.05s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

```text
   Compiling sodashitsu-workspace-files v0.1.0 (/workspaces/sodashiitsu-rust/crates/workspace-files)
   Compiling sodashitsu-work-inspection v0.1.0 (/workspaces/sodashiitsu-rust/crates/work-inspection)
   Compiling sodashitsu-tasks v0.1.0 (/workspaces/sodashiitsu-rust/crates/tasks)
   Compiling sodashitsu-server v0.1.0 (/workspaces/sodashiitsu-rust/crates/server)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 57.31s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-server/0b27f09972bd8ab8/out/sodashitsu_server-0b27f09972bd8ab8)

running 5 tests
test runtime::tasks::operator::machine::project_skill::tests::catalogue_byte_and_count_budgets_are_independent ... ok
test runtime::bridge::service_tests::operator_skill::operator_project_skill_bridge_has_dedicated_scope_and_typed_results ... FAILED
test runtime::tasks::hub_tests::operator_skill::operator_project_skill_shares_physical_io_through_cancellation_and_timeout ... FAILED
test runtime::tasks::hub_tests::operator_skill::operator_project_skill_keeps_one_current_catalogue_through_publication ... ok
test runtime::tasks::hub_tests::operator_skill::operator_project_skill_failed_capacity_admission_preserves_the_previous_catalogue ... ok

failures:

---- runtime::bridge::service_tests::operator_skill::operator_project_skill_bridge_has_dedicated_scope_and_typed_results stdout ----

thread 'runtime::bridge::service_tests::operator_skill::operator_project_skill_bridge_has_dedicated_scope_and_typed_results' (2439933) panicked at crates/server/src/runtime/bridge/service_tests/operator_skill.rs:152:5:
[72, 84, 84, 80, 47, 49, 46, 49, 32, 52, 48, 52, 32, 78, 111, 116, 32, 70, 111, 117, 110, 100, 13, 10, 99, 111, 110, 116, 101, 110, 116, 45, 116, 121, 112, 101, 58, 32, 97, 112, 112, 108, 105, 99, 97, 116, 105, 111, 110, 47, 106, 115, 111, 110, 13, 10, 99, 97, 99, 104, 101, 45, 99, 111, 110, 116, 114, 111, 108, 58, 32, 110, 111, 45, 115, 116, 111, 114, 101, 13, 10, 99, 111, 110, 110, 101, 99, 116, 105, 111, 110, 58, 32, 99, 108, 111, 115, 101, 13, 10, 99, 111, 110, 116, 101, 110, 116, 45, 108, 101, 110, 103, 116, 104, 58, 32, 51, 48, 13, 10, 100, 97, 116, 101, 58, 32, 70, 114, 105, 44, 32, 50, 48, 32, 78, 111, 118, 32, 50, 48, 50, 54, 32, 48, 56, 58, 53, 53, 58, 48, 54, 32, 71, 77, 84, 13, 10, 13, 10, 123, 34, 101, 114, 114, 111, 114, 34, 58, 123, 34, 99, 111, 100, 101, 34, 58, 34, 110, 111, 116, 95, 102, 111, 117, 110, 100, 34, 125, 125]
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace

---- runtime::tasks::hub_tests::operator_skill::operator_project_skill_shares_physical_io_through_cancellation_and_timeout stdout ----

thread 'runtime::tasks::hub_tests::operator_skill::operator_project_skill_shares_physical_io_through_cancellation_and_timeout' (2439936) panicked at crates/server/src/runtime/tasks/hub_tests/operator_skill.rs:290:31:
unexpected error after physical I/O joined: NotFound


failures:
    runtime::bridge::service_tests::operator_skill::operator_project_skill_bridge_has_dedicated_scope_and_typed_results
    runtime::tasks::hub_tests::operator_skill::operator_project_skill_shares_physical_io_through_cancellation_and_timeout

test result: FAILED. 3 passed; 2 failed; 0 ignored; 0 measured; 854 filtered out; finished in 2.49s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

```text
   Compiling sodashitsu-workspace-files v0.1.0 (/workspaces/sodashiitsu-rust/crates/workspace-files)
   Compiling sodashitsu-work-inspection v0.1.0 (/workspaces/sodashiitsu-rust/crates/work-inspection)
   Compiling sodashitsu-tasks v0.1.0 (/workspaces/sodashiitsu-rust/crates/tasks)
   Compiling sodashitsu-server v0.1.0 (/workspaces/sodashiitsu-rust/crates/server)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 58.20s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-server/0b27f09972bd8ab8/out/sodashitsu_server-0b27f09972bd8ab8)

running 1 test
test runtime::bridge::service_tests::operator_skill::operator_project_skill_bridge_has_dedicated_scope_and_typed_results ... FAILED

failures:

---- runtime::bridge::service_tests::operator_skill::operator_project_skill_bridge_has_dedicated_scope_and_typed_results stdout ----

thread 'runtime::bridge::service_tests::operator_skill::operator_project_skill_bridge_has_dedicated_scope_and_typed_results' (2441680) panicked at crates/server/src/runtime/bridge/service_tests/operator_skill.rs:139:9:
[72, 84, 84, 80, 47, 49, 46, 49, 32, 50, 48, 48, 32, 79, 75, 13, 10, 99, 111, 110, 116, 101, 110, 116, 45, 116, 121, 112, 101, 58, 32, 97, 112, 112, 108, 105, 99, 97, 116, 105, 111, 110, 47, 106, 115, 111, 110, 13, 10, 99, 97, 99, 104, 101, 45, 99, 111, 110, 116, 114, 111, 108, 58, 32, 110, 111, 45, 115, 116, 111, 114, 101, 13, 10, 99, 111, 110, 110, 101, 99, 116, 105, 111, 110, 58, 32, 99, 108, 111, 115, 101, 13, 10, 99, 111, 110, 116, 101, 110, 116, 45, 108, 101, 110, 103, 116, 104, 58, 32, 55, 53, 56, 13, 10, 100, 97, 116, 101, 58, 32, 70, 114, 105, 44, 32, 50, 48, 32, 78, 111, 118, 32, 50, 48, 50, 54, 32, 48, 56, 58, 53, 54, 58, 48, 55, 32, 71, 77, 84, 13, 10, 13, 10, 123, 34, 111, 112, 101, 114, 97, 116, 105, 111, 110, 34, 58, 34, 108, 105, 115, 116, 34, 44, 34, 114, 101, 97, 100, 95, 105, 100, 34, 58, 34, 53, 53, 102, 100, 54, 50, 51, 56, 45, 52, 49, 55, 49, 45, 52, 101, 57, 99, 45, 57, 55, 52, 53, 45, 57, 52, 102, 57, 53, 49, 99, 54, 48, 57, 49, 57, 34, 44, 34, 114, 101, 113, 117, 101, 115, 116, 95, 105, 100, 34, 58, 34, 51, 102, 101, 53, 53, 102, 56, 48, 45, 102, 97, 55, 48, 45, 52, 55, 101, 54, 45, 57, 57, 98, 54, 45, 102, 97, 50, 53, 52, 98, 100, 55, 54, 101, 102, 98, 34, 44, 34, 114, 101, 115, 117, 108, 116, 34, 58, 123, 34, 99, 97, 116, 97, 108, 111, 103, 117, 101, 95, 105, 100, 34, 58, 34, 98, 49, 100, 57, 98, 52, 50, 102, 45, 53, 52, 57, 54, 45, 52, 99, 48, 53, 45, 97, 100, 99, 50, 45, 98, 56, 102, 100, 54, 97, 49, 48, 97, 99, 48, 54, 34, 44, 34, 100, 105, 97, 103, 110, 111, 115, 116, 105, 99, 115, 34, 58, 91, 93, 44, 34, 100, 117, 112, 108, 105, 99, 97, 116, 101, 115, 34, 58, 48, 44, 34, 101, 120, 112, 105, 114, 101, 115, 95, 97, 116, 34, 58, 49, 55, 57, 53, 49, 54, 53, 53, 54, 55, 50, 57, 57, 44, 34, 107, 105, 110, 100, 34, 58, 34, 99, 111, 100, 101, 120, 34, 44, 34, 112, 97, 114, 116, 105, 97, 108, 34, 58, 102, 97, 108, 115, 101, 44, 34, 114, 117, 108, 101, 115, 34, 58, 91, 93, 44, 34, 115, 107, 105, 108, 108, 115, 34, 58, 91, 123, 34, 100, 101, 115, 99, 114, 105, 112, 116, 105, 111, 110, 34, 58, 34, 115, 99, 111, 112, 101, 100, 34, 44, 34, 100, 101, 115, 99, 114, 105, 112, 116, 105, 111, 110, 95, 100, 101, 102, 97, 117, 108, 116, 34, 58, 102, 97, 108, 115, 101, 44, 34, 105, 100, 34, 58, 34, 102, 102, 54, 49, 57, 56, 97, 102, 45, 55, 97, 52, 100, 45, 52, 56, 52, 52, 45, 57, 53, 54, 56, 45, 57, 52, 56, 54, 48, 102, 54, 97, 52, 52, 55, 48, 34, 44, 34, 110, 97, 109, 101, 34, 58, 34, 101, 120, 97, 109, 112, 108, 101, 34, 44, 34, 110, 97, 109, 101, 95, 100, 101, 102, 97, 117, 108, 116, 34, 58, 102, 97, 108, 115, 101, 44, 34, 110, 111, 110, 115, 116, 97, 110, 100, 97, 114, 100, 95, 110, 97, 109, 101, 34, 58, 102, 97, 108, 115, 101, 44, 34, 112, 97, 116, 104, 34, 58, 34, 101, 120, 97, 109, 112, 108, 101, 47, 83, 75, 73, 76, 76, 46, 109, 100, 34, 44, 34, 115, 111, 117, 114, 99, 101, 34, 58, 123, 34, 97, 110, 99, 101, 115, 116, 111, 114, 34, 58, 48, 44, 34, 114, 111, 108, 101, 34, 58, 34, 112, 114, 111, 106, 101, 99, 116, 34, 125, 44, 34, 118, 101, 114, 115, 105, 111, 110, 34, 58, 34, 102, 52, 100, 48, 99, 53, 49, 54, 52, 50, 54, 97, 56, 56, 53, 98, 99, 48, 102, 98, 50, 57, 56, 53, 50, 102, 56, 53, 98, 101, 50, 48, 49, 52, 51, 99, 99, 55, 48, 101, 51, 51, 52, 56, 50, 98, 97, 97, 57, 98, 51, 48, 97, 100, 97, 55, 53, 53, 53, 50, 57, 101, 99, 99, 34, 125, 93, 44, 34, 119, 111, 114, 107, 115, 112, 97, 99, 101, 95, 105, 100, 34, 58, 34, 52, 50, 51, 53, 98, 53, 53, 56, 45, 102, 57, 55, 56, 45, 52, 53, 52, 97, 45, 57, 102, 53, 51, 45, 101, 51, 54, 53, 57, 50, 99, 55, 53, 56, 98, 98, 34, 125, 44, 34, 114, 117, 110, 95, 105, 100, 34, 58, 34, 100, 52, 99, 50, 54, 101, 51, 55, 45, 56, 100, 50, 53, 45, 52, 53, 57, 101, 45, 98, 57, 54, 55, 45, 49, 54, 56, 51, 99, 54, 49, 54, 102, 98, 50, 53, 34, 44, 34, 119, 111, 114, 107, 115, 112, 97, 99, 101, 95, 105, 100, 34, 58, 34, 52, 50, 51, 53, 98, 53, 53, 56, 45, 102, 57, 55, 56, 45, 52, 53, 52, 97, 45, 57, 102, 53, 51, 45, 101, 51, 54, 53, 57, 50, 99, 55, 53, 56, 98, 98, 34, 125]
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    runtime::bridge::service_tests::operator_skill::operator_project_skill_bridge_has_dedicated_scope_and_typed_results

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 858 filtered out; finished in 0.11s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

## T3 — AのUnixとOpenSSHの応答相関

Bの実資料の本文とSHA-256、実Relayでの正しい応答、正しい型で `read_id`・`kind`・`item_id` だけを変えた応答の拒否を確認した。実ソケットの公開直前ログアウトで一覧本文を止め、1バイト公開した読取りは残りのフレームを送らずに閉じた。CLIの入力・stderrと使用法、型付きのUnix応答を確認した。点検R1の指摘2件を修正し、R2の残指摘は0件。

公開ガードを外した負対照では実ソケット2件が失敗した。Relayの相関をワークスペースIDだけにした負対照では `read_id` 検査で1件失敗した。それぞれ変更前のソースへ復元し、`cmp` と正例の再実行で確認した。

```text
   Compiling sodashitsu-server v0.1.0 (/workspaces/sodashiitsu-rust/crates/server)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 54.75s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-server/0b27f09972bd8ab8/out/sodashitsu_server-0b27f09972bd8ab8)

running 2 tests
test runtime::machines::scope::tests::machine_launch::operator_skill_publication::skill_publication_stops_an_incomplete_read_reply_after_logout ... FAILED
test runtime::machines::scope::tests::machine_launch::operator_skill_publication::skill_publication_withholds_a_complete_catalogue_after_logout ... FAILED

failures:

---- runtime::machines::scope::tests::machine_launch::operator_skill_publication::skill_publication_stops_an_incomplete_read_reply_after_logout stdout ----

thread 'runtime::machines::scope::tests::machine_launch::operator_skill_publication::skill_publication_stops_an_incomplete_read_reply_after_logout' (2474092) panicked at crates/server/src/runtime/machines/scope/tests/machine_launch/operator_file_publication.rs:143:35:
project response reached the pane before revocation: (Running(Target { pane_id: 6429c76a-052a-4570-86db-1b85f51cd486, run_id: 1e2b8605-7649-4c47-bb88-cb8d071fddd5 }), [123, 34, 111, 112, 101, 114, 97, 116, 105, 111, 110, 34, 58, 34, 114, 101, 97, 100, 34, 44, 34, 114, 101, 115, 117, 108, 116, 34, 58, 123, 34, 99, 97, 116, 97, 108, 111, 103, 117, 101, 95, 105, 100, 34, 58, 34, 98, 99, 97, 98, 99, 51, 98, 97, 45, 56, 51, 52, 50, 45, 52, 49, 97, 99, 45, 56, 101, 53, 97, 45, 48, 48, 99, 52, 55, 102, 56, 49, 57, 54, 55, 99, 34, 44, 34, 105, 116, 101, 109, 95, 105, 100, 34, 58, 34, 101, 97, 50, 51, 99, 97, 101, 101, 45, 57, 101, 101, 97, 45, 52, 52, 56, 49, 45, 97, 102, 49, 57, 45, 55, 56, 50, 52, 98, 100, 49, 98, 54, 57, 101, 53, 34, 44, 34, 112, 97, 116, 104, 34, 58, 34, 114, 101, 102, 101, 114, 101, 110, 99, 101, 115, 47, 101, 120, 97, 109, 112, 108, 101, 46, 109, 100, 34, 44, 34, 116, 101, 120, 116, 34, 58, 34, 66, 45, 111, 110, 108, 121, 32, 115, 107, 105, 108, 108, 32, 114, 101, 102, 101, 114, 101, 110, 99, 101, 34, 44, 34, 118, 101, 114, 115, 105, 111, 110, 34, 58, 34, 56, 56, 100, 52, 98, 52, 56, 102, 55, 102, 49, 53, 54, 48, 49, 102, 52, 55, 56, 52, 52, 102, 98, 57, 55, 97, 50, 49, 100, 98, 100, 56, 57, 99, 98, 53, 52, 101, 98, 52, 51, 100, 51, 57, 56, 100, 57, 52, 54, 56, 52, 56, 50, 102, 56, 54, 52, 56, 51, 56, 48, 49, 53, 55, 34, 125, 44, 34, 118, 101, 114, 115, 105, 111, 110, 34, 58, 49, 125, 10])
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace

---- runtime::machines::scope::tests::machine_launch::operator_skill_publication::skill_publication_withholds_a_complete_catalogue_after_logout stdout ----

thread 'runtime::machines::scope::tests::machine_launch::operator_skill_publication::skill_publication_withholds_a_complete_catalogue_after_logout' (2474093) panicked at crates/server/src/runtime/machines/scope/tests/machine_launch/operator_file_publication.rs:143:35:
project response reached the pane before revocation: (Running(Target { pane_id: 0c92fd76-bf53-4aef-8329-d2c935460d0f, run_id: dcc76f0b-80ca-4b15-8898-7652f573a365 }), [123, 34, 111, 112, 101, 114, 97, 116, 105, 111, 110, 34, 58, 34, 108, 105, 115, 116, 34, 44, 34, 114, 101, 115, 117, 108, 116, 34, 58, 123, 34, 99, 97, 116, 97, 108, 111, 103, 117, 101, 95, 105, 100, 34, 58, 34, 53, 48, 51, 98, 50, 102, 48, 50, 45, 57, 49, 97, 53, 45, 52, 101, 99, 55, 45, 98, 56, 99, 50, 45, 55, 56, 56, 100, 52, 55, 51, 97, 98, 51, 97, 102, 34, 44, 34, 100, 105, 97, 103, 110, 111, 115, 116, 105, 99, 115, 34, 58, 91, 93, 44, 34, 100, 117, 112, 108, 105, 99, 97, 116, 101, 115, 34, 58, 48, 44, 34, 101, 120, 112, 105, 114, 101, 115, 95, 97, 116, 34, 58, 49, 55, 57, 53, 49, 54, 53, 57, 52, 48, 53, 55, 56, 44, 34, 107, 105, 110, 100, 34, 58, 34, 99, 111, 100, 101, 120, 34, 44, 34, 112, 97, 114, 116, 105, 97, 108, 34, 58, 102, 97, 108, 115, 101, 44, 34, 114, 117, 108, 101, 115, 34, 58, 91, 93, 44, 34, 115, 107, 105, 108, 108, 115, 34, 58, 91, 123, 34, 100, 101, 115, 99, 114, 105, 112, 116, 105, 111, 110, 34, 58, 34, 66, 45, 111, 110, 108, 121, 32, 115, 107, 105, 108, 108, 34, 44, 34, 100, 101, 115, 99, 114, 105, 112, 116, 105, 111, 110, 95, 100, 101, 102, 97, 117, 108, 116, 34, 58, 102, 97, 108, 115, 101, 44, 34, 105, 100, 34, 58, 34, 50, 52, 48, 57, 99, 52, 57, 54, 45, 100, 54, 53, 102, 45, 52, 100, 52, 102, 45, 57, 100, 48, 57, 45, 55, 102, 57, 57, 101, 50, 52, 50, 49, 53, 49, 53, 34, 44, 34, 110, 97, 109, 101, 34, 58, 34, 115, 99, 111, 112, 101, 100, 34, 44, 34, 110, 97, 109, 101, 95, 100, 101, 102, 97, 117, 108, 116, 34, 58, 102, 97, 108, 115, 101, 44, 34, 110, 111, 110, 115, 116, 97, 110, 100, 97, 114, 100, 95, 110, 97, 109, 101, 34, 58, 102, 97, 108, 115, 101, 44, 34, 112, 97, 116, 104, 34, 58, 34, 115, 99, 111, 112, 101, 100, 47, 83, 75, 73, 76, 76, 46, 109, 100, 34, 44, 34, 115, 111, 117, 114, 99, 101, 34, 58, 123, 34, 97, 110, 99, 101, 115, 116, 111, 114, 34, 58, 48, 44, 34, 114, 111, 108, 101, 34, 58, 34, 112, 114, 111, 106, 101, 99, 116, 34, 125, 44, 34, 118, 101, 114, 115, 105, 111, 110, 34, 58, 34, 50, 102, 55, 97, 52, 52, 48, 97, 50, 57, 99, 100, 98, 56, 97, 57, 48, 99, 101, 98, 102, 50, 97, 97, 56, 52, 100, 97, 101, 100, 102, 56, 49, 102, 101, 99, 52, 100, 52, 57, 52, 50, 52, 48, 101, 48, 102, 52, 97, 54, 99, 50, 101, 99, 101, 53, 101, 97, 57, 98, 56, 97, 99, 99, 34, 125, 93, 44, 34, 119, 111, 114, 107, 115, 112, 97, 99, 101, 95, 105, 100, 34, 58, 34, 55, 52, 49, 99, 54, 102, 102, 51, 45, 49, 57, 48, 101, 45, 52, 98, 99, 48, 45, 98, 50, 55, 55, 45, 52, 101, 48, 98, 100, 54, 49, 56, 56, 102, 53, 56, 34, 125, 44, 34, 118, 101, 114, 115, 105, 111, 110, 34, 58, 49, 125, 10])


failures:
    runtime::machines::scope::tests::machine_launch::operator_skill_publication::skill_publication_stops_an_incomplete_read_reply_after_logout
    runtime::machines::scope::tests::machine_launch::operator_skill_publication::skill_publication_withholds_a_complete_catalogue_after_logout

test result: FAILED. 0 passed; 2 failed; 0 ignored; 0 measured; 859 filtered out; finished in 0.18s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

```text
   Compiling sodashitsu-tasks v0.1.0 (/workspaces/sodashiitsu-rust/crates/tasks)
   Compiling sodashitsu-server v0.1.0 (/workspaces/sodashiitsu-rust/crates/server)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 56.08s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-server/0b27f09972bd8ab8/out/sodashitsu_server-0b27f09972bd8ab8)

running 1 test
test runtime::machines::scope::tests::machine_launch::operator_skill_publication::skill_publication_withholds_a_complete_catalogue_after_logout ... FAILED

failures:

---- runtime::machines::scope::tests::machine_launch::operator_skill_publication::skill_publication_withholds_a_complete_catalogue_after_logout stdout ----

thread 'runtime::machines::scope::tests::machine_launch::operator_skill_publication::skill_publication_withholds_a_complete_catalogue_after_logout' (2491946) panicked at crates/server/src/runtime/machines/scope/tests/machine_launch/operator_skill_publication.rs:216:13:
read_id
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    runtime::machines::scope::tests::machine_launch::operator_skill_publication::skill_publication_withholds_a_complete_catalogue_after_logout

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 860 filtered out; finished in 0.18s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

## T4 — CLI・MCPと実OpenSSH

- `cargo test --offline --locked -p sodactl --bin sodactl work_mcp` は16件成功。候補の選択に必要な引数だけを受け付け、失敗にも元のJSON-RPC IDを返した。
- `SODA_TEST_SODACTL_BIN="$PWD/target/debug/sodactl" cargo test --offline --locked -p sodashitsu-server --lib skill_publication_mcp_ -- --ignored` は1件成功。公開直前と1バイト公開後に実ログアウトし、応答の元ID、一件のエラー、Bの本文を含まないこと、Unix側で後続フレームがないことを確認した。
- `scripts/smoke_machine_operator_project_skill.py` は実OpenSSHとRust・Node.jsの4実PTYを使った。固定Bだけの一覧・規約・スキル・資料の本文と版がCLI/MCPで一致した。旧カタログ、別担当、通常ペインを拒否し、切断後は同じ初期化済みMCPプロセスからの要求も拒否した。

```json
{"actual_open_ssh_project_skill_mcp": true, "sdk_ptys": ["rust", "node", "rust", "node"], "catalogue_rule_skill_and_asset_match_cli": 4, "escaped_asset_bytes": 524288, "normal_and_foreign_pane_denied": true, "revoked_same_live_pty_and_mcp_process": 4}
```

## 受け入れ基準

- AC1 合格。CLIとMCPの両方でCodex・Claudeの一覧を取得し、規約・スキル・付属資料の本文と版を照合した。
- AC2 合格。Aのルートと実cwd、Bの親・隣接・隔離HOMEの内容を区別した。別担当と通常ペインの専用経路を拒否し、通常の探索では実際に親・HOME・システムの候補を得た。
- AC3 合格。Bの実体、版、現在のID、相関、期限、件数と容量、I/Oの物理枠を確認した。Aの初回公開前と部分公開後のログアウトで本文を抑えた。MCPの返答は元IDを保持した。
- AC4 合格。両SDKの4実PTYで固定Bだけを参照し、回線切断後に同じライブのPTYとMCPプロセスから拒否を確認した。本文が全てエスケープされる512 KiBの資料も欠落なく取得できた。

## 起動確認

`deb1065b0f5aa2189e5feffdb69c082dfba63f2b` を別のworktreeと隔離したHOME・TMPDIRでリリースビルドした。Rust284件、Node.js SDK14件、実OpenSSHの4シナリオ、インストール済みのCodexとClaude Codeの連携2件を確認した。Rustの主テストランで除外された実stdio 5件は、同じリリースバイナリを指定して別に実行した。実エンジンは隔離した設定で同梱ツールを発見し、他サーバの同名ツールと区別した。検証worktreeに追跡対象の変更はなく、aidev設定も元の52件とSHA-256に戻した。 [生ログ](external-machine-operator-project-skill-mcp-r1.log) [実行証跡](external-machine-operator-project-skill-mcp-r1.json)

```text
smoke: pass (exit 0, 2 本)
```

## 未検証の穴

本作業の担当経路はLinuxで検証した。Windows・macOSの配布と実機受け入れ、および実エンジンの対話入力の端から端の確認は、全体台帳で追跡する。

## 最終R1差し戻しの検証

Aの直列化を外し、Bでエンコードの前にカタログを確定する順序へ戻した。以下は `CARGO_INCREMENTAL=0 cargo test --offline --locked -p sodashitsu-server --lib skill` の生出力。実Aの旧応答が未完の間に次の一覧が受付済みになり、実Bの一覧が503で失敗したあと旧IDも404になった。変更した両ソースを復元し、`cmp` で一致を確認した。

```text
   Compiling sodashitsu-server v0.1.0 (/workspaces/sodashiitsu-rust/crates/server)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 58.59s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-server/0b27f09972bd8ab8/out/sodashitsu_server-0b27f09972bd8ab8)

running 10 tests
test runtime::machines::scope::tests::machine_launch::operator_skill_publication::skill_publication_mcp_preserves_rpc_id_and_withholds_b_content_after_logout ... ignored, requires the built sodactl executable in SODA_TEST_SODACTL_BIN
test runtime::tasks::operator::machine::project_skill::tests::catalogue_byte_and_count_budgets_are_independent ... ok
test runtime::work::tests::actual_session_core_catalogue_rule_skill_and_resource_are_readable ... ok
test runtime::http::work::tests::actual_session_inspects_and_reads_rule_skill_and_literal_resource ... ok
test runtime::bridge::service_tests::operator_skill::operator_project_skill_bridge_has_dedicated_scope_and_typed_results ... FAILED
test runtime::machines::scope::tests::machine_launch::operator_skill_publication::skill_publication_withholds_a_complete_catalogue_after_logout ... FAILED
test runtime::tasks::hub_tests::operator_skill::operator_project_skill_keeps_one_current_catalogue_through_publication ... ok
test runtime::machines::scope::tests::machine_launch::operator_skill_publication::skill_publication_stops_an_incomplete_read_reply_after_logout ... ok
test runtime::tasks::hub_tests::operator_skill::operator_project_skill_failed_capacity_admission_preserves_the_previous_catalogue ... ok
test runtime::tasks::hub_tests::operator_skill::operator_project_skill_shares_physical_io_through_cancellation_and_timeout ... ok

failures:

---- runtime::bridge::service_tests::operator_skill::operator_project_skill_bridge_has_dedicated_scope_and_typed_results stdout ----

thread 'runtime::bridge::service_tests::operator_skill::operator_project_skill_bridge_has_dedicated_scope_and_typed_results' (2570690) panicked at crates/server/src/runtime/bridge/service_tests/operator_skill.rs:122:5:
old catalogue after failed publication: [72, 84, 84, 80, 47, 49, 46, 49, 32, 52, 48, 52, 32, 78, 111, 116, 32, 70, 111, 117, 110, 100, 13, 10, 99, 111, 110, 116, 101, 110, 116, 45, 116, 121, 112, 101, 58, 32, 97, 112, 112, 108, 105, 99, 97, 116, 105, 111, 110, 47, 106, 115, 111, 110, 13, 10, 99, 97, 99, 104, 101, 45, 99, 111, 110, 116, 114, 111, 108, 58, 32, 110, 111, 45, 115, 116, 111, 114, 101, 13, 10, 99, 111, 110, 110, 101, 99, 116, 105, 111, 110, 58, 32, 99, 108, 111, 115, 101, 13, 10, 99, 111, 110, 116, 101, 110, 116, 45, 108, 101, 110, 103, 116, 104, 58, 32, 51, 48, 13, 10, 100, 97, 116, 101, 58, 32, 70, 114, 105, 44, 32, 50, 48, 32, 78, 111, 118, 32, 50, 48, 50, 54, 32, 48, 57, 58, 51, 49, 58, 50, 56, 32, 71, 77, 84, 13, 10, 13, 10, 123, 34, 101, 114, 114, 111, 114, 34, 58, 123, 34, 99, 111, 100, 101, 34, 58, 34, 110, 111, 116, 95, 102, 111, 117, 110, 100, 34, 125, 125]
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace

---- runtime::machines::scope::tests::machine_launch::operator_skill_publication::skill_publication_withholds_a_complete_catalogue_after_logout stdout ----

thread 'runtime::machines::scope::tests::machine_launch::operator_skill_publication::skill_publication_withholds_a_complete_catalogue_after_logout' (2570693) panicked at crates/server/src/runtime/machines/scope/tests/machine_launch/operator_skill_publication.rs:139:21:
assertion `left == right` failed: new list before old skill response
  left: Running(Target { pane_id: 5d3ea996-4aef-47a4-b8d7-8a3575594fe2, run_id: 0923ce6b-ce0d-4806-92ec-a044e78418ed })
 right: Rejected(Busy)


failures:
    runtime::bridge::service_tests::operator_skill::operator_project_skill_bridge_has_dedicated_scope_and_typed_results
    runtime::machines::scope::tests::machine_launch::operator_skill_publication::skill_publication_withholds_a_complete_catalogue_after_logout

test result: FAILED. 7 passed; 2 failed; 1 ignored; 0 measured; 852 filtered out; finished in 4.09s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

復元後の同じテストは9件成功し、実CLIのstdio試験も1件成功した。フォーマットと差分検査は通過した。

修正後の `a7fb4cd001c5ece300f235d519aef4013d6c4e0f` は隔離した別worktreeでリリースビルドした。Rust38件はスキル関連9件、追跡する他の担当経路24件、リリース実stdio5件。実OpenSSHと両SDKの4実PTYも再検証し、取得対象・512 KiB・切断後の認可を確認した。 [生ログ](external-machine-operator-project-skill-mcp-r2.log) [実行証跡](external-machine-operator-project-skill-mcp-r2.json)

```text
smoke: pass (exit 0, 2 本)
```
