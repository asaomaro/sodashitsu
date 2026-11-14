# テスト結果: terminal response role

## 実行したもの
T1 terminal package41tests成功。T2は元133case×両widthの各op後にOwner/Replica/split Replicaの両buffer/modes/metadataを比較し、復元/role/応答も確認。元fixture全bytes不変（fixture-audit.json）。release terminal_smoke成功。workspace fmt/clippy all-features all-targets -D warnings/test all-features/default check all-targets/release all-features all-targets成功。248passed/0failed/0ignored、48suites（compile-fail docs2含む）。全体を理由なく繰り返していない。kernel/Pythonは不変更で前workの試験は今回の件数に重複計上しない。外部13smoke/最終独立reviewも成功。

## 受け入れ基準ごとの判定
- AC1: pass — 既存constructor Ownerの応答/元133×2・47/92/50pathを含む全248tests成功、全fixture bytes不変。
- AC2: pass — 元133×両幅の各op後のstate/metadata一致と空応答、query family15種/3000反復、native直接count/byte超過の抑止を確認。Ownerの同入力は応答/Poisonedを実際に観測。
- AC3: pass — partial parser/checkpoint/restore/context/notify/resize/resetと有限budgets、4負対照の失敗/復旧/positiveを確認。
- AC4: pass — taskcheck/cross指摘0、全体検証成功。外部13smoke成功、fresh最終review R1指摘0、task単位local commitと最終着地を記録。親T3は未完了。

## 失敗の証跡
所有役割の保全を外す4つのmutation controlをruntime失敗→exact bytes/hash復旧→positiveで検証。既存製品にあったbugの再現ではなく、この新機能の感度検査。native経路の最初の試行はunit testの完全名にtests::を付け忘れ0件実行で成功したため負対照として採用せず、正しい完全名で1件を実行して失敗を確認した。初回rawも保持する。

### negative-native-filter-miss.txt

```text
   Compiling sodashitsu-terminal v0.1.0 (/workspaces/sodashiitsu-rust/crates/terminal)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.44s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-terminal/18da2bb428b9e5c9/out/sodashitsu_terminal-18da2bb428b9e5c9)

running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 5 filtered out; finished in 0.00s

```

### negative-csi.txt

```text
   Compiling sodashitsu-terminal v0.1.0 (/workspaces/sodashiitsu-rust/crates/terminal)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.48s
     Running tests/response_role.rs (target/debug/build/sodashitsu-terminal/f2b448c87f7beda7/out/response_role-f2b448c87f7beda7)

running 1 test
test replicas_suppress_all_query_families_without_response_poison ... FAILED

failures:

---- replicas_suppress_all_query_families_without_response_poison stdout ----

thread 'replicas_suppress_all_query_families_without_response_poison' (3582151) panicked at crates/terminal/tests/response_role.rs:38:46:
called `Result::unwrap()` on an `Err` value: Poisoned
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    replicas_suppress_all_query_families_without_response_poison

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 3 filtered out; finished in 0.01s

error: test failed, to rerun pass `-p sodashitsu-terminal --test response_role`
```

### negative-native.txt

```text
   Compiling sodashitsu-terminal v0.1.0 (/workspaces/sodashiitsu-rust/crates/terminal)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.40s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-terminal/18da2bb428b9e5c9/out/sodashitsu_terminal-18da2bb428b9e5c9)

running 1 test
test tests::replica_native_events_never_enter_or_overflow_the_response_queue ... FAILED

failures:

---- tests::replica_native_events_never_enter_or_overflow_the_response_queue stdout ----

thread 'tests::replica_native_events_never_enter_or_overflow_the_response_queue' (3583085) panicked at crates/terminal/src/lib.rs:477:9:
assertion failed: !sink.poisoned()
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    tests::replica_native_events_never_enter_or_overflow_the_response_queue

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 4 filtered out; finished in 0.00s

error: test failed, to rerun pass `-p sodashitsu-terminal --lib`
```

### negative-restore.txt

```text
   Compiling sodashitsu-terminal v0.1.0 (/workspaces/sodashiitsu-rust/crates/terminal)
warning: field `role` is never read
   --> crates/terminal/src/lib.rs:218:5
    |
216 | pub struct Checkpoint {
    |            ---------- field in this struct
217 |     config: Config,
218 |     role: ResponseRole,
    |     ^^^^
    |
    = note: `Checkpoint` has a derived impl for the trait `Clone`, but this is intentionally ignored during dead code analysis
    = note: `#[warn(dead_code)]` (part of `#[warn(unused)]`) on by default

warning: `sodashitsu-terminal` (lib) generated 1 warning
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.49s
     Running tests/response_role.rs (target/debug/build/sodashitsu-terminal/f2b448c87f7beda7/out/response_role-f2b448c87f7beda7)

running 1 test
test role_survives_partial_parser_checkpoint_context_notify_resize_and_reset ... FAILED

failures:

---- role_survives_partial_parser_checkpoint_context_notify_resize_and_reset stdout ----

thread 'role_survives_partial_parser_checkpoint_context_notify_resize_and_reset' (3583515) panicked at crates/terminal/tests/response_role.rs:56:13:
assertion `left == right` failed
  left: Owner
 right: Replica
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    role_survives_partial_parser_checkpoint_context_notify_resize_and_reset

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 3 filtered out; finished in 0.00s

error: test failed, to rerun pass `-p sodashitsu-terminal --test response_role`
```

### negative-reset.txt

```text
   Compiling sodashitsu-terminal v0.1.0 (/workspaces/sodashiitsu-rust/crates/terminal)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.47s
     Running tests/response_role.rs (target/debug/build/sodashitsu-terminal/f2b448c87f7beda7/out/response_role-f2b448c87f7beda7)

running 1 test
test role_survives_partial_parser_checkpoint_context_notify_resize_and_reset ... FAILED

failures:

---- role_survives_partial_parser_checkpoint_context_notify_resize_and_reset stdout ----

thread 'role_survives_partial_parser_checkpoint_context_notify_resize_and_reset' (3583968) panicked at crates/terminal/tests/response_role.rs:77:9:
assertion `left == right` failed
  left: Owner
 right: Replica
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    role_survives_partial_parser_checkpoint_context_notify_resize_and_reset

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 3 filtered out; finished in 0.00s

error: test failed, to rerun pass `-p sodashitsu-terminal --test response_role`
```

## 起動確認（smoke）
committed HEAD 5bfaf36、/tmp/soda-role-external-btjyzr9b/worktreeで13entrypoints成功。新たなCLI/UI入口はなく既存terminal smokeへrole検証を追加したため、smokeCommandsの追加は不要。設定exact bytes復元はexternal-smoke-env.json。

```text
smoke: 20261114-terminal-response-role
$ cd /tmp/soda-role-external-btjyzr9b/worktree && ./scripts/smoke
smoke: release CLI file/hex, raw bytes, UTF-8/BOM and error contracts passed (9 invocations)
$ cd /tmp/soda-role-external-btjyzr9b/worktree && ./scripts/smoke --lines
smoke: release line CLI, UTF-8/BOM, partial EOF and 4 MiB bounds passed (9 invocations)
$ cd /tmp/soda-role-external-btjyzr9b/worktree && ./scripts/smoke --process
process smoke: 2 explicit runtimes, UTF-8, stderr and EOF cleanup passed
$ cd /tmp/soda-role-external-btjyzr9b/worktree && ./scripts/smoke --launch
launch smoke: native, Node PATH resolution and legacy shell; environment, argv, NDJSON and EOF passed
launch smoke: native, Node PATH resolution and legacy shell; environment, argv, NDJSON and EOF passed
explicit custom runtime executed: True
$ cd /tmp/soda-role-external-btjyzr9b/worktree && ./scripts/smoke --flow
flow smoke: 2 explicit runtimes, bounded queue, 600 notifications, dropped counts and EOF passed
$ cd /tmp/soda-role-external-btjyzr9b/worktree && ./scripts/smoke --contracts
contracts: structure/manifest links/synthetic inputs passed (578 rows, 1140 cases)
performance protocol/corpus: regeneration matches
$ cd /tmp/soda-role-external-btjyzr9b/worktree && ./scripts/smoke --requests
request smoke: 2 explicit runtimes, UTF8/length/JSON/UTF16/reset/sticky-stop and cleanup passed
$ cd /tmp/soda-role-external-btjyzr9b/worktree && ./scripts/smoke --input
input smoke: 2 explicit runtimes, real line pacing, UTF8/sanitized/tail logs, EOF and stop during rate wait passed
$ cd /tmp/soda-role-external-btjyzr9b/worktree && ./scripts/smoke --persist
persistence_smoke: read/lock/replace/cancel/pending/cleanup passed
persistence_smoke: release two-process read/modify/write passed
$ cd /tmp/soda-role-external-btjyzr9b/worktree && ./scripts/smoke --config
config smoke: user/project/root/digest/approve/deny/revoke/disabled/reload/future preservation passed; no extension executed
$ cd /tmp/soda-role-external-btjyzr9b/worktree && ./scripts/smoke --json-boundary
JSON boundary smoke: 2 explicit runtimes, 90 replies/notifications, budget failure, bad-line reset, LF and cleanup passed
$ cd /tmp/soda-role-external-btjyzr9b/worktree && ./scripts/smoke --controller
controller smoke: 2 explicit runtimes; hello, panes, features, errors, restart, screen-only disable and shutdown passed
$ cd /tmp/soda-role-external-btjyzr9b/worktree && ./scripts/smoke --terminal
terminal smoke: 2 width profiles, buffers/history, resize, checkpoint/replay, reset, attributes, reverse wrap, compatible queries/metadata/context notifications, explicit replica reply suppression; finite adoption only
smoke: pass (exit 0, 13 本)
```

## 未検証の穴（skip / 環境不足）
実PTY/TUI接続/live/ANSI serializer/全OSは対象外、親T3未完了。
