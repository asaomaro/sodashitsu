# テスト結果: B private bridge

## 正式検証 R1
committed 8df73c42b0c73de41dbd983cccb4c63ae19c937a、外部worktree/独立target/private HOMEで恒久 --machine-bridge を実行。persist cleanup3/Core46は成功。server libは460 passed / 2 failed / 0 ignoredで停止し、integration/actual processは未実行。config32本はexact SHA復元、external tracked clean。

## 失敗の証跡
```text
$ ./scripts/aidev smoke
smoke: 20261118-native-machine-connections/02-bridge
note: 起動確認は work 全体の性質なので、記録は親 20261118-native-machine-connections に刻みます
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && ./scripts/smoke --machine-bridge

running 3 tests
...
test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 26 filtered out; finished in 0.00s


running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s


running 8 tests
........
test result: ok. 8 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s


running 9 tests
.........
test result: ok. 9 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s


running 20 tests
....................
test result: ok. 20 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s


running 9 tests
.........
test result: ok. 9 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s


running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s


running 462 tests
.................................................................................. 82/462
runtime::apps::journal::tests::config_deadline_keeps_owned_io_pending_until_actual_late_settlement_and_retention --- FAILED
....................................................................................... 170/462
.......................................... 212/462
runtime::displays::api_tests::body_chunks_reject_lease_drop_source_change_and_unsubscribe_before_more_author_bytes --- FAILED
....................................................................................... 300/462
....................................................................................... 387/462
...........................................................................
failures:

---- runtime::apps::journal::tests::config_deadline_keeps_owned_io_pending_until_actual_late_settlement_and_retention stdout ----

thread 'runtime::apps::journal::tests::config_deadline_keeps_owned_io_pending_until_actual_late_settlement_and_retention' (1959510) panicked at crates/server/src/runtime/apps/tests.rs:215:9:
assertion failed: report.complete

---- runtime::displays::api_tests::body_chunks_reject_lease_drop_source_change_and_unsubscribe_before_more_author_bytes stdout ----

thread 'runtime::displays::api_tests::body_chunks_reject_lease_drop_source_change_and_unsubscribe_before_more_author_bytes' (1962795) panicked at crates/server/src/runtime/displays/settings/tests.rs:114:46:
called `Result::unwrap()` on an `Err` value: Closed


failures:
    runtime::apps::journal::tests::config_deadline_keeps_owned_io_pending_until_actual_late_settlement_and_retention
    runtime::displays::api_tests::body_chunks_reject_lease_drop_source_change_and_unsubscribe_before_more_author_bytes

test result: FAILED. 460 passed; 2 failed; 0 ignored; 0 measured; 0 filtered out; finished in 96.54s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
smoke: fail (exit 101)
```

## 未検証の穴
- R1 failedのため正式受入していない。display shutdownのClosedと、serverを使わない既存apps Controller fixtureのincompleteをscoped再現・切り分けする。
- A SSH/proxy/管理Vueと二server共同受入は03〜05/親、実第二UID/他OS/正式PSSは後続。
