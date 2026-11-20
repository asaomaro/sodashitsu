# 検証 — 固定Bの作業メモ

## T1 — メモの共用保存とストレージのロック

独立した二つの物理workerで同じ元ペインへ保存した。最初の処理を最終認可後に停止し、呼出側を切断してから旧版の保存を試した。続いて実配置後の読戻しを停止し、配置で更新された版でも試した。どちらも先行の物理I/Oが終わるまで保存できなかった。決着を `TargetEffect::Replaced`、Bの本文とSHA-256、旧版を使った更新の拒否、最新の版による更新で確認した。

ステージがリンクの場合でも、本文が同じ保存は既存版を返す。版の指定が間違った新規作成は競合を返す。物理配置が必要な書き込みは拒否し、リンク先の内容が変わらないことを確認した。

作成直後とマーカー書込み前のロック取得の取消しで、その後の同じ名前を直ちに取得できた。掃除の途中に別の処理が同じ実体のflockを所有している場合、その名前を残した。

## 負対照

以下は、ロックを取得しないメモ処理、取得途中の旧掃除経路、配置直後の早期解放と非更新時のステージアクセス、掃除前のflockを外した順に確認した生出力。各差分を復元して `cmp` で一致を確認した。

```text
   Compiling sodashitsu-server v0.1.0 (/workspaces/sodashiitsu-rust/crates/server)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 56.32s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-server/0b27f09972bd8ab8/out/sodashitsu_server-0b27f09972bd8ab8)

running 1 test
test runtime::panes::hub::topology::tests::reports::binding_storage::memory::work_memory_file_lease_orders_independent_owners_before_version_check ... FAILED

failures:

---- runtime::panes::hub::topology::tests::reports::binding_storage::memory::work_memory_file_lease_orders_independent_owners_before_version_check stdout ----

thread 'runtime::panes::hub::topology::tests::reports::binding_storage::memory::work_memory_file_lease_orders_independent_owners_before_version_check' (2651924) panicked at crates/server/src/runtime/panes/tests/../../work_binding/memory/tests.rs:550:5:
the competing operation completed while the first owner held its lease
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    runtime::panes::hub::topology::tests::reports::binding_storage::memory::work_memory_file_lease_orders_independent_owners_before_version_check

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 862 filtered out; finished in 0.04s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

```text
   Compiling sodashitsu-persist v0.1.0 (/workspaces/sodashiitsu-rust/crates/persist)
warning: function `remove_if_owned` is never used
   --> crates/persist/src/lock.rs:320:8
    |
320 |     fn remove_if_owned(parent: &ParentDir<'_>, name: &Path, owned: Identity) -> Result<()> {
    |        ^^^^^^^^^^^^^^^
    |
    = note: `#[warn(dead_code)]` (part of `#[warn(unused)]`) on by default

warning: `sodashitsu-persist` (lib test) generated 1 warning
    Finished `test` profile [unoptimized + debuginfo] target(s) in 1.79s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-persist/7d1fbfffcca9bad0/out/sodashitsu_persist-7d1fbfffcca9bad0)

running 2 tests
test lock::linux::tests::cancellation_after_create_removes_the_unclaimed_lock ... FAILED
test lock::linux::tests::cancellation_before_marker_removes_the_uninitialized_lock ... FAILED

failures:

---- lock::linux::tests::cancellation_after_create_removes_the_unclaimed_lock stdout ----

thread 'lock::linux::tests::cancellation_after_create_removes_the_unclaimed_lock' (2679055) panicked at crates/persist/src/lock.rs:378:13:
unfinished acquisition left a lock
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace

---- lock::linux::tests::cancellation_before_marker_removes_the_uninitialized_lock stdout ----

thread 'lock::linux::tests::cancellation_before_marker_removes_the_uninitialized_lock' (2679056) panicked at crates/persist/src/lock.rs:378:13:
unfinished acquisition left a lock


failures:
    lock::linux::tests::cancellation_after_create_removes_the_unclaimed_lock
    lock::linux::tests::cancellation_before_marker_removes_the_uninitialized_lock

test result: FAILED. 0 passed; 2 failed; 0 ignored; 0 measured; 33 filtered out; finished in 0.00s

error: test failed, to rerun pass `-p sodashitsu-persist --lib`
```

```text
   Compiling sodashitsu-persist v0.1.0 (/workspaces/sodashiitsu-rust/crates/persist)
   Compiling sodashitsu-workspace-files v0.1.0 (/workspaces/sodashiitsu-rust/crates/workspace-files)
   Compiling sodashitsu-extension-host v0.1.0 (/workspaces/sodashiitsu-rust/crates/extension-host)
   Compiling sodashitsu-agent-usage v0.1.0 (/workspaces/sodashiitsu-rust/crates/agent-usage)
   Compiling sodashitsu-work-inspection v0.1.0 (/workspaces/sodashiitsu-rust/crates/work-inspection)
   Compiling sodashitsu-tasks v0.1.0 (/workspaces/sodashiitsu-rust/crates/tasks)
   Compiling sodashitsu-extension-package v0.1.0 (/workspaces/sodashiitsu-rust/crates/extension-package)
   Compiling sodashitsu-server v0.1.0 (/workspaces/sodashiitsu-rust/crates/server)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 1m 01s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-server/0b27f09972bd8ab8/out/sodashitsu_server-0b27f09972bd8ab8)

running 13 tests
test runtime::panes::hub::topology::tests::reports::binding_storage::memory::work_memory_does_not_prepare_in_a_symlinked_stage_and_keeps_reads_available ... FAILED
test runtime::panes::hub::topology::tests::reports::binding_storage::memory::work_memory_rechecks_directory_and_allows_pty_while_write_waits ... ok
test runtime::panes::hub::topology::tests::reports::binding_storage::local_work_memory_requires_current_parent_revision_and_physical_project ... ok
test runtime::panes::hub::topology::tests::reports::binding_storage::memory::work_memory_reads_without_creation_and_competes_by_content_version ... ok
test runtime::panes::hub::topology::tests::reports::binding_storage::memory::work_memory_recovers_when_preparation_has_abandoned_owned_shape ... ok
test runtime::panes::hub::topology::tests::reports::memory_http::actual_http_work_memory_revoked_after_rename_reveals_no_effect_until_new_login ... ok
test runtime::panes::hub::topology::tests::reports::binding_storage::memory::work_memory_rechecks_count_with_owned_preparation_present ... ok
test runtime::panes::hub::topology::tests::reports::memory_http::actual_http_work_memory_binds_body_slots_before_read_and_recovers_on_disconnect ... ok
test runtime::panes::hub::topology::tests::reports::binding_storage::memory::work_memory_has_count_size_mode_and_link_boundaries ... ok
test runtime::panes::hub::topology::tests::reports::binding_storage::memory::work_memory_and_binding_clear_share_the_writer_and_cancel_unpublished_data ... ok
test runtime::panes::hub::topology::tests::reports::memory_http::actual_http_work_memory_checks_authority_and_round_trips_maximum_escaping ... ok
test runtime::panes::hub::topology::tests::reports::binding_storage::memory::work_memory_file_lease_orders_independent_owners_before_version_check ... FAILED
test runtime::panes::hub::topology::tests::reports::binding_storage::memory::work_memory_after_deadline_reports_unknown_and_preserves_actual_bytes ... ok

failures:

---- runtime::panes::hub::topology::tests::reports::binding_storage::memory::work_memory_does_not_prepare_in_a_symlinked_stage_and_keeps_reads_available stdout ----

thread 'runtime::panes::hub::topology::tests::reports::binding_storage::memory::work_memory_does_not_prepare_in_a_symlinked_stage_and_keeps_reads_available' (2682000) panicked at crates/server/src/runtime/panes/tests/../../work_binding/memory/tests.rs:474:34:
called `Result::unwrap()` on an `Err` value: Unsupported
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace

---- runtime::panes::hub::topology::tests::reports::binding_storage::memory::work_memory_file_lease_orders_independent_owners_before_version_check stdout ----

thread 'runtime::panes::hub::topology::tests::reports::binding_storage::memory::work_memory_file_lease_orders_independent_owners_before_version_check' (2682001) panicked at crates/server/src/runtime/panes/tests/../../work_binding/memory/tests.rs:614:5:
the competitor used the new version before the first owner's physical readback


failures:
    runtime::panes::hub::topology::tests::reports::binding_storage::memory::work_memory_does_not_prepare_in_a_symlinked_stage_and_keeps_reads_available
    runtime::panes::hub::topology::tests::reports::binding_storage::memory::work_memory_file_lease_orders_independent_owners_before_version_check

test result: FAILED. 11 passed; 2 failed; 0 ignored; 0 measured; 850 filtered out; finished in 5.45s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

```text
   Compiling sodashitsu-persist v0.1.0 (/workspaces/sodashiitsu-rust/crates/persist)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 1.72s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-persist/7d1fbfffcca9bad0/out/sodashitsu_persist-7d1fbfffcca9bad0)

running 1 test
test lock::linux::tests::cancellation_leaves_the_name_while_another_collector_has_the_flock ... FAILED

failures:

---- lock::linux::tests::cancellation_leaves_the_name_while_another_collector_has_the_flock stdout ----

thread 'lock::linux::tests::cancellation_leaves_the_name_while_another_collector_has_the_flock' (2709478) panicked at crates/persist/src/lock.rs:457:13:
cancellation unlinked a lock held by another collector
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    lock::linux::tests::cancellation_leaves_the_name_while_another_collector_has_the_flock

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 35 filtered out; finished in 0.00s

error: test failed, to rerun pass `-p sodashitsu-persist --lib`
```

## T1 の復元後の結果

`cargo test --offline --locked -p sodashitsu-persist --features io --lib lock::linux::tests::` は4件、同crateの `--test locks` は9件、`cargo test --offline --locked -p sodashitsu-server --lib work_memory` は13件すべて成功。フォーマットと差分検査も成功。

## T2 — Bの同じ依頼元ペインと専用HTTP

二つの有効な担当を同じBの元アプリペインから順に起動し、第三の担当を別のBの元ペインから起動した。専用HTTPで通常ペインの対象外、誤ったrunの拒否、同じ名前の作成と同版の競合を確認した。異なる元ペインの同名メモは分離された。512 KiBのファイル編集と大きい本文の受信枠を共有し、専用のメモ本文は256 KiBまで全体をエスケープして読み書きできる。1バイト超過は拒否され、二つの異なる名前で同時作成しても199件から200件に留まった。

メモ領域を配置前、読み取りのエンコード後、書き込みのエンコード後に各々差し替えた。旧内容または成功結果なしの409を実HTTPで受け取り、元と差し替え先のディスクを照合した。Bのプロジェクト自体が差し替わった場合にも同じ公開制御を確認した。配置後にメモ保存の実HTTPを切断し、別の実ファイル観測と併せて二枠を占有する間は503となり、物理終了後は保持した本文と版を読み戻した。

一覧の応答は0件、1件、200件を私用の応答上限へ収めた。要求用JSON上限、Bのルート最終確認、メモ領域の最終確認を各々戻した負対照が失敗し、各ソースを `cmp` で復元した。

```text
   Compiling sodashitsu-tasks v0.1.0 (/workspaces/sodashiitsu-rust/crates/tasks)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 2.37s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-tasks/fbfa59bc168f9562/out/sodashitsu_tasks-fbfa59bc168f9562)

running 1 test
test machine_operator::project_memory::tests::project_memory_lists_the_full_ordered_capacity_in_one_reply ... FAILED

failures:

---- machine_operator::project_memory::tests::project_memory_lists_the_full_ordered_capacity_in_one_reply stdout ----

thread 'machine_operator::project_memory::tests::project_memory_lists_the_full_ordered_capacity_in_one_reply' (2750977) panicked at crates/tasks/src/machine_operator/project_memory/tests.rs:147:37:
could not encode 1 entries: Limit
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    machine_operator::project_memory::tests::project_memory_lists_the_full_ordered_capacity_in_one_reply

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 81 filtered out; finished in 0.00s

error: test failed, to rerun pass `-p sodashitsu-tasks --lib`
```

```text
   Compiling sodashitsu-tasks v0.1.0 (/workspaces/sodashiitsu-rust/crates/tasks)
   Compiling sodashitsu-server v0.1.0 (/workspaces/sodashiitsu-rust/crates/server)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 55.94s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-server/0b27f09972bd8ab8/out/sodashitsu_server-0b27f09972bd8ab8)

running 1 test
test runtime::bridge::service_tests::operator_memory::operator_project_memory_bridge_holds_shared_slots_and_refuses_replaced_areas ... FAILED

failures:

---- runtime::bridge::service_tests::operator_memory::operator_project_memory_bridge_holds_shared_slots_and_refuses_replaced_areas stdout ----

thread 'runtime::bridge::service_tests::operator_memory::operator_project_memory_bridge_holds_shared_slots_and_refuses_replaced_areas' (2754001) panicked at crates/server/src/runtime/bridge/service_tests/operator_memory.rs:415:5:
assertion failed: rejected.starts_with(b"HTTP/1.1 409")
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    runtime::bridge::service_tests::operator_memory::operator_project_memory_bridge_holds_shared_slots_and_refuses_replaced_areas

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 864 filtered out; finished in 0.06s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

```text
   Compiling sodashitsu-server v0.1.0 (/workspaces/sodashiitsu-rust/crates/server)
warning: fields `names` and `parents` are never read
  --> crates/server/src/runtime/work_binding/memory/directory.rs:26:5
   |
25 | pub(in crate::runtime) struct AreaWitness {
   |                               ----------- fields in this struct
26 |     names: [PathBuf; DEPTH],
   |     ^^^^^
27 |     parents: Vec<(Identity, OwnedFd)>,
   |     ^^^^^^^
   |
   = note: `#[warn(dead_code)]` (part of `#[warn(unused)]`) on by default

warning: method `verify` is never used
  --> crates/server/src/runtime/work_binding/memory/directory.rs:31:31
   |
30 | impl AreaWitness {
   | ---------------- method in this implementation
31 |     pub(in crate::runtime) fn verify(
   |                               ^^^^^^

warning: `sodashitsu-server` (lib test) generated 2 warnings
    Finished `test` profile [unoptimized + debuginfo] target(s) in 54.07s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-server/0b27f09972bd8ab8/out/sodashitsu_server-0b27f09972bd8ab8)

running 1 test
test runtime::bridge::service_tests::operator_memory::operator_project_memory_bridge_holds_shared_slots_and_refuses_replaced_areas ... FAILED

failures:

---- runtime::bridge::service_tests::operator_memory::operator_project_memory_bridge_holds_shared_slots_and_refuses_replaced_areas stdout ----

thread 'runtime::bridge::service_tests::operator_memory::operator_project_memory_bridge_holds_shared_slots_and_refuses_replaced_areas' (2824433) panicked at crates/server/src/runtime/bridge/service_tests/operator_memory.rs:430:9:
memo area changed before publication
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    runtime::bridge::service_tests::operator_memory::operator_project_memory_bridge_holds_shared_slots_and_refuses_replaced_areas

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 865 filtered out; finished in 0.12s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

T2の最終確認は、既存メモのプロトコル5件、Bの型3件、実HTTP3件、通常バインド13件が通過した。通常バインドはエンコード後の領域照合用のFDを複製しない。

## T3 — Aの専用SSH経路と実ペインソケット

ペイン専用の型と行の境界を確認するRustプロトコル9件、メモ専用wire4件が通過。実ソケットでは未送信の拒否、Bで保存した後に応答を失った場合の結果不明と読戻し、公開前・1バイト公開後のログアウトを観測した。書き込み本文の版と応答IDを照合し、相関する確定拒否はBのファイルを変えない。実ブリッジのデータキューで通常検査の直後にAの接続世代を無効化する試験も追加した。

### T3 の負対照

まず中継応答のID照合と、未送信拒否の区別を一時的に外した。二つの試験が該当箇所で失敗し、他の実公開試験は1件通過した。

```text
---- runtime::machines::scope::tests::machine_launch::operator_memory_publication::memory_publication_reads_one_committed_write_after_losing_the_reply stdout ----

thread 'runtime::machines::scope::tests::machine_launch::operator_memory_publication::memory_publication_reads_one_committed_write_after_losing_the_reply' (2853490) panicked at crates/server/src/runtime/machines/scope/tests/machine_launch/operator_memory_publication.rs:302:13:
operation_id
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace

---- runtime::machines::scope::tests::machine_launch::operator_memory_publication::memory_publication_preserves_an_unsent_write_refusal stdout ----

thread 'runtime::machines::scope::tests::machine_launch::operator_memory_publication::memory_publication_preserves_an_unsent_write_refusal' (2853489) panicked at crates/server/src/runtime/machines/scope/tests/machine_launch/operator_memory_publication.rs:147:13:
assertion `left == right` failed
  left: Some(Rejected(OutcomeUnknown))
 right: Some(Rejected(Unauthorized))


failures:
    runtime::machines::scope::tests::machine_launch::operator_memory_publication::memory_publication_preserves_an_unsent_write_refusal
    runtime::machines::scope::tests::machine_launch::operator_memory_publication::memory_publication_reads_one_committed_write_after_losing_the_reply

test result: FAILED. 1 passed; 2 failed; 0 ignored; 0 measured; 866 filtered out; finished in 9.59s

```

物理ポーリングの認可を外した負対照では、通常検査の直後に認可を失ったキューの一部が送信された。

```text
---- runtime::machines::scope::tests::machine_launch::operator_memory_publication::memory_publication_fences_the_physical_send_after_scope_revocation stdout ----

thread 'runtime::machines::scope::tests::machine_launch::operator_memory_publication::memory_publication_fences_the_physical_send_after_scope_revocation' (2895254) panicked at crates/server/src/runtime/machines/scope/tests/machine_launch/operator_memory_publication.rs:171:13:
an invalidated scope must prevent the first physical byte: Some(Rejected(OutcomeUnknown))
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    runtime::machines::scope::tests::machine_launch::operator_memory_publication::memory_publication_fences_the_physical_send_after_scope_revocation

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 869 filtered out; finished in 0.15s

```

両方とも元のソースを復元し `cmp` で一致を確認した。

復元後の実ペイン・実中継は4件成功、失敗0件。キュー後・物理送信前にAの世代を無効化した試験では未送信の拒否になり、Bの保存先の本文とinodeが同一だった。

## T4 — 同梱MCPと両SDKの実OpenSSH

- `cargo test --offline --locked -p sodactl` で95件成功、失敗0件。メモのMCP引数・RPC ID・エスケープした256 KiBと1バイト超過、既存の非書込み/EOF/編集の制限を確認した。
- 実 `sodactl work mcp` を起動した公開試験6件が通過。新しいメモ試験は、未送信・保存後の応答喪失・読取りと保存の公開前/一部公開後の各失効で元のRPC IDを保持し、応答喪失後に一回の保存結果を読めることを確認した。
- 実OpenSSHでRust・Node.jsの各元ペインから同じ元ペインに属する新しい担当を起動した。4実PTYはB側でメモを共有する範囲だけ読み書きできた。A側のルートとcwdの同名ファイル、Bの別元ペイン、通常ペインを区別した。空のメモ・全エスケープ256 KiB・1バイト超過と内容不変を確認し、リンクへの読取り・更新を拒否して、リンクとその先の本文・版・inodeが変わらないことを確認した。回線切断後は同じ4つのMCP子でpingに応答した後、メモ本文なしの拒否を返した。

## 配布用コミットの隔離検証

対象はコミット `99a9fbc867a3eba3d6abbd8b9a7f84d0dd23ef2f`。別の作業ツリー、専用target・HOME・TMPDIRから、配布用バイナリをビルドした。

| 条件 | 実経路と結果 |
|---|---|
| AC1 | 作成・版付き更新・競合、空の本文と256 KiB、1バイト超過、199件からの競合と200件上限、リンクの読取り・更新の拒否を確認。通常メモと共有する排他、実I/Oと大きな入力の枠も検証した。 |
| AC2 | 両SDKから二つの元ペインと計4実PTYを起動。固定Bの同じ元ペインを共有し、通常ペイン、別元ペイン、Aの同名データを区別した。 |
| AC3 | 相関ID・本文版・未送信・確定後の応答喪失、保存の一回効果・同じ担当からの読戻し、公開前と一部公開後の認可失効を確認した。 |
| AC4 | 実OpenSSHと同梱MCP、通常と失効したペイン、制限違反を照合した。規約・スキル、ファイル編集、Gitの実SSH・MCPも再実行して通過した。 |

Rust延べ178件、Node.js SDK 14件。実OpenSSHのメモ・規約とスキル・ファイルとGitの3シナリオが通過した。最終グループに実stdioの6件を含む。aidev smokeは3本成功、失敗0。外部作業ツリーの追跡対象は未変更、起動確認構成は元の52件へ復元した。 [実行ログ](external-machine-operator-project-memory-mcp-r1.log) [実行結果](external-machine-operator-project-memory-mcp-r1.json)

## T5 — 上限超過の型付き応答

本文の型検証で256 KiB+1のMCP要求に元RPC IDを付けたresource_limitを返した。要求受付のカウンターは後続の不正入力も含めて増えなかった。旧エラー分類に一時的に戻すと以下で失敗し、復元とcmp後には1件が成功した。

```text
---- work_mcp::tests::memory::memory_tool_parses_scoped_notes_and_keeps_rpc_ids_at_the_size_bound stdout ----

thread 'work_mcp::tests::memory::memory_tool_parses_scoped_notes_and_keeps_rpc_ids_at_the_size_bound' (2976508) panicked at crates/sodactl/src/work_mcp/tests/memory.rs:82:13:
assertion `left == right` failed
  left: Object {"error": String("invalid_arguments")}
 right: Object {"error": Object {"message": String("resource_limit"), "name": String("ProjectMemoryError")}}
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    work_mcp::tests::memory::memory_tool_parses_scoped_notes_and_keeps_rpc_ids_at_the_size_bound

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 48 filtered out; finished in 0.06s

```

## T6 — 保存直前の対象と公開時の依頼ロック

通常メモ14件、Bの専用HTTP3件に成功。認可後・配置前にリンクを差し替えた場合は元のファイル、リンク先、リンク自身を残す。Bの応答エンコード後に実体を確認する間、依頼レコードのロックを取得できた。非Linux用の同じAPIは既存のUnsupported結果を返す。実行確認はLinux。

### 負対照 · 配置前の最終述語を外す

```text
---- runtime::panes::hub::topology::tests::reports::binding_storage::memory::work_memory_refuses_a_link_installed_after_write_authorization stdout ----

thread 'runtime::panes::hub::topology::tests::reports::binding_storage::memory::work_memory_refuses_a_link_installed_after_write_authorization' (3009880) panicked at crates/server/src/runtime/panes/tests/../../work_binding/memory/tests.rs:535:5:
assertion failed: matches!(result, Outcome::Finished(Ok(Err(Error::Unsupported))))
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    runtime::panes::hub::topology::tests::reports::binding_storage::memory::work_memory_refuses_a_link_installed_after_write_authorization

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 871 filtered out; finished in 0.14s

```

### 負対照 · 領域検査をレコードのロック内に戻す

```text
---- runtime::bridge::service_tests::operator_memory::operator_project_memory_bridge_uses_the_original_b_pane_and_serializes_commits stdout ----

thread 'runtime::bridge::service_tests::operator_memory::operator_project_memory_bridge_uses_the_original_b_pane_and_serializes_commits' (3084818) panicked at crates/server/src/runtime/bridge/service_tests/operator_memory.rs:234:5:
checking the memory area must leave the operator records unlocked
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    runtime::bridge::service_tests::operator_memory::operator_project_memory_bridge_uses_the_original_b_pane_and_serializes_commits

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 871 filtered out; finished in 0.14s

```

どちらの負対照も元に戻し、元ファイルとcmpで一致を確認した。

## T7 — 実OpenSSHでの競合、実体変更、通信中断

実OpenSSHとRust・Node.jsの両SDKで、同じ元ペインから起動した二担当による新規作成・版付き更新を計4回競合させた。更新の本文は現行版と異なる文面を使い、各回で成功と競合を一件ずつ確認した。接続先BのFDから固定ディレクトリの取得を観測し、書き込みロックを解放する前に実体を置き換えた。2ケースとも、移した元と置き換えた側のメモを変更しなかった。

応答をOpenSSH中継で止めた2件は、実際の配置済みの本文とinodeを観測した後に元RPC IDのoutcome_unknownを返した。同じ担当の読戻しで内容・版とinodeが一致し、書き込み要求は一回だった。別接続で、ロード済み応答の一部がAのUnixソケットに配置されてからログアウトした。呼び出し側が受信を再開してもAは続きを送らず、MCPは元のIDで本文を含まない拒否を返した。並行した保存はOpenSSHのチャネル開始応答を中継で止め、ログアウト後もデータを送らず、Bの本文・inodeが維持された。

## 差し戻し後の配布用隔離検証

配布用コミット `9504cbfc79844fccc89a8020b0d5d6c3740b44ad` を別作業ツリー・独立したtarget・作業用HOMEからビルド。Rust 179件、Node.js SDK 14件、aidev smokeの実OpenSSHを含む3本が通過した。通常メモ14件、Bの専用HTTP3件、起動と認可30件、実stdio公開6件を含む。全ケースをLinuxで検証し、非Linuxの実行は未検証。

AC1を実MCPのCRUD・上限・上限超過の型、AC2を両SDKの同じ元ペインへの共有と別元ペインの拒否、AC3とAC4を実OpenSSHの競合4件・領域差し替え2件・返信喪失後の読戻し2件・未送信1件・公開途中の失効1件と通常メモの回帰で再確認した。保持している回線を切った後も同じMCP子4つが元のRPC IDで拒否した。外部のファイル操作との順序保証は設計に記した。 [配布用の実行ログ](external-machine-operator-project-memory-mcp-r2.log) [実行結果](external-machine-operator-project-memory-mcp-r2.json)

## T9 — 実OpenSSHの競合を物理的に観測する

同じ元ペインのリースを試験側で保持した。Rust・Node.jsの二組について、作成と更新の各回に、二つの専用SSHチャネルとBの二つの実ディレクトリFDを観測し、双方とも未応答の状態でリースを解放した。4回とも、一方だけが成功して同じ版を読み戻せた。先行処理を直列に完了しただけでは試験の解放条件に達しない。実OpenSSHの全シナリオはデバッグビルドで通過した。

## T8 — 予備照合と最終公開の間で領域が変わる場合

実BのHTTP応答をエンコード後、領域の予備照合を済ませた時点で止めた。領域を置き換えた後に進めるとHTTP 409となり旧本文を含めず、次の要求では新しい領域の本文を取得した。最後に照合する名前は保持FDに対し最大3回。依頼レコードのロックを使わずに行う予備照合の回帰、最終root、Bの現行認可を維持する。rustixを使った最終コードでBの専用HTTPは3件通過。

最終の名前照合を外すと以下の出力で失敗し、復元後は成功した。ソースの一致はcmpで確認した。

```text
---- runtime::bridge::service_tests::operator_memory::operator_project_memory_bridge_holds_shared_slots_and_refuses_replaced_areas stdout ----

thread 'runtime::bridge::service_tests::operator_memory::operator_project_memory_bridge_holds_shared_slots_and_refuses_replaced_areas' (3125148) panicked at crates/server/src/runtime/bridge/service_tests/operator_memory.rs:430:5:
must reject the replacement after the preliminary witness
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    runtime::bridge::service_tests::operator_memory::operator_project_memory_bridge_holds_shared_slots_and_refuses_replaced_areas

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 871 filtered out; finished in 0.07s

```

## 配布前の実行確認 R3

プロダクトのコミット `ec59a8ecfbbfee043e25bd92bb1ab5250908d67a` を外部worktreeに置き、専用HOMEで配布用バイナリをビルドした。Rust 48件、Node.js 14件、実OpenSSHのメモと規約・スキルの2系統が通過した。メモの4競合では、Bでリースを保持した間に2つのSSHチャネルと2つの物理ディレクトリFDを観測した。公開直前の領域の置換を拒否する実HTTP検証、両SDKの返信喪失からの再読取り、未送信とMCP公開中のログイン失効も確認した。外部worktreeはtracked変更なしで、通常のsmoke設定52本を復元した。R2から影響した経路を再検証した。 [集計](external-machine-operator-project-memory-mcp-r3.json) [生出力](external-machine-operator-project-memory-mcp-r3.log)

## T10 — Bの物理I/O二枠を別接続で確認

RustとNode.jsの両SDKで新規保存と版付き更新を競合させた。保持リースの間、一件の書き込みだけを始めたときは読み取りにBがHTTP 200を返した。二つの保存を送った後は同じ読み取りにHTTP 503を返した。リース解放後はHTTP 200と同じ本文・版を返した。読み取りは別の実OpenSSH接続で現行の独立した担当として認可した。Aの転送枠とBの書き込み本文枠を使わず、Bで共用する二枠の占有を観測する。両SDKで各2件確認した。保存は各組で一方が成功し、もう一方は版競合になった。

負対照では、隔離した試験コピーで第二の保存を開始せず、同じ枠の観測を試した。第一の保存を保持していてもHTTP 200が続き、HTTP 503を待つ検査で期限になった。プロダクトと正試験のソースは変更していない。

## 配布前の実行確認 R4

外部worktreeのコミット `80dda47` と専用HOMEで、実OpenSSHのメモ1系統が通過した。R3以降にプロダクトソースと依存の差分がないことを照合し、その配布用バイナリを使った。四つの競合すべてで別の現行担当からBの200・503・200を観測した。単一コマンド時のaidev出力を集計側で再照合し、通常設定52本と外部worktreeの追跡ファイルを確認した。 [集計](external-machine-operator-project-memory-mcp-r4.json) [生出力](external-machine-operator-project-memory-mcp-r4.log)
