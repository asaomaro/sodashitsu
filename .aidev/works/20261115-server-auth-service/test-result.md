# 検証記録: server auth

## T2
新server crateはdefault空/auth opt-in。原典AuthFile36case、cookie scenario60操作+境界38、timestamp10（canonical対応/明示拒否）、Node crypto6vector、input budget/secret Debug/CSPRNGを検証。2実blocking jobのticketを捨てても両job完了までpermitを保持し、3job目はBusy。unit1+integration5=6passed、0failed/ignored。最初のclippyは固定chunks_exact lintを指摘、as_chunksへ等価補正後clippy/default/scoped6tests成功（recheck logs）。

## 未検証の穴
actor/storage/rotation lifecycleはT3。HTTP/WS/Origin/OTP/実state IOは後続。canonical以外のtimestamp/JSON/予算差は安全に拒否し親T6全受入は今回で閉じない。

## T3
server scoped20passed/0failed/0ignored、clippy allfeatures/alltargets成功。39scenario106stepのresult/data/memory/writeCount/revoked/version完全一致。12lifecycle試験で遅延保存中の即時失効、caller ticket drop後の保存/通知、保存/entropy失敗後のfailed latchと回復、32件上限で拒否時state不変、連続reset、load待ち中reset、unsupported時刻で新規authを作らない、全caller drop後drain、reply再取得禁止、live ID1MiB上限、sink panic、runtime終了時失効を確認。最初のclippyはtestの明示drop済MutexGuardにもscopeを要求し、bracesへ等価補正した。

worker guardをfirst poll後へ戻すfix-only負対照は再buildしたtestの狙ったassertionで失敗。pure memory fixtureだけで実process/file store/endpointは作らず、例外終了でfixture自体も破棄される。guard-negative-control.jsonのfixed/restored SHA一致、exact bytes復旧後positive成功。

### negative-unpolled-guard.txt

```text
   Compiling sodashitsu-server v0.1.0 (/workspaces/sodashiitsu-rust/crates/server)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.58s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-server/6c31790dfff36abe/out/sodashitsu_server-6c31790dfff36abe)

running 1 test
test auth::worker::tests::dropping_unpolled_worker_invalidates_owned_authority ... FAILED

failures:

---- auth::worker::tests::dropping_unpolled_worker_invalidates_owned_authority stdout ----

thread 'auth::worker::tests::dropping_unpolled_worker_invalidates_owned_authority' (4040246) panicked at crates/server/src/auth/worker.rs:445:9:
unpolled worker drop retained authority without invalidation
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    auth::worker::tests::dropping_unpolled_worker_invalidates_owned_authority

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 1 filtered out; finished in 0.00s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

### 残る制約
storage save失敗/永久pendingの耐久性は完了と区別する。failed resetは現processで旧版を拒否するが、失敗したディスク更新の再起動跨ぎ保証は提供しない。後続persist/serverがwriter所有/結果不明/起動/切替を結線してから製品受入する。transportの失敗時接続close、Origin/OTP、他OS/実資格情報はこのworkで未検証。

## T3 R1修正後
rootはqueued/active reset/active logoutの3取消経路を追加し、修正前に実際のruntime終了で3件とも通知assertion失敗（t3-revocations-before-fix.txt）。owned revocation leaseを要求/処理自身へ持たせ、保存失敗時Logoutも通知し、worker guardがclosing確定後にReceiverをdrainするfenceを追加した。修正後16 lifecycle、原典106step、基礎/guardを合わせscoped24passed/0failed/0ignored、fmt/clippy成功（t3-server-tests-r2.txt/t3-clippy-r2.txt）。

修正だけを外す3負対照（ownership-negative-controls.json）は、revocation Drop無効化で3経路、Logout失敗時通知の無効化で1経路、unpolled guard birthを戻して1経路の狙ったruntime失敗をそれぞれ観測。各source exact bytes/hash復旧後positive成功。最新3proofのfixed SHAは現worker bytesに一致する。最初のguard proofはlease導入前の履歴として残し、最新proofと混同しない。全fixtureはpure memoryで、runtime終了/stack破棄で回収、実process/file store/endpointを作っていない。

### negative-revocation-drop.txt

```text
   Compiling sodashitsu-server v0.1.0 (/workspaces/sodashiitsu-rust/crates/server)
warning: fields `shared` and `reset` are never read
  --> crates/server/src/auth/worker.rs:58:5
   |
56 | pub(crate) struct Revocations {
   |                   ----------- fields in this struct
57 |     ids: Option<Vec<Secret>>,
58 |     shared: Arc<Shared>,
   |     ^^^^^^
59 |     sink: Arc<dyn RevocationSink>,
60 |     reset: bool,
   |     ^^^^^
   |
   = note: `#[warn(dead_code)]` (part of `#[warn(unused)]`) on by default

warning: `sodashitsu-server` (lib) generated 1 warning
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.70s
     Running tests/auth_lifecycle.rs (target/debug/build/sodashitsu-server/e491089066124358/out/auth_lifecycle-e491089066124358)

running 3 tests
test runtime_abort_active_logout_notifies ... FAILED
test runtime_abort_active_reset_notifies ... FAILED
test runtime_abort_queued_reset_notifies ... FAILED

failures:

---- runtime_abort_active_logout_notifies stdout ----

thread 'runtime_abort_active_logout_notifies' (4065067) panicked at crates/server/tests/auth_lifecycle.rs:579:5:
pending revocation lost during runtime abort: active-logout
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace

---- runtime_abort_active_reset_notifies stdout ----

thread 'runtime_abort_active_reset_notifies' (4065071) panicked at crates/server/tests/auth_lifecycle.rs:579:5:
pending revocation lost during runtime abort: active-reset

---- runtime_abort_queued_reset_notifies stdout ----

thread 'runtime_abort_queued_reset_notifies' (4065112) panicked at crates/server/tests/auth_lifecycle.rs:579:5:
pending revocation lost during runtime abort: queued-reset


failures:
    runtime_abort_active_logout_notifies
    runtime_abort_active_reset_notifies
    runtime_abort_queued_reset_notifies

test result: FAILED. 0 passed; 3 failed; 0 ignored; 0 measured; 13 filtered out; finished in 3.21s

error: test failed, to rerun pass `-p sodashitsu-server --test auth_lifecycle`
```

### negative-logout-error-notify.txt

```text
   Compiling sodashitsu-server v0.1.0 (/workspaces/sodashiitsu-rust/crates/server)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.62s
     Running tests/auth_lifecycle.rs (target/debug/build/sodashitsu-server/e491089066124358/out/auth_lifecycle-e491089066124358)

running 1 test
test failed_logout_still_notifies_invalidated_session ... FAILED

failures:

---- failed_logout_still_notifies_invalidated_session stdout ----

thread 'failed_logout_still_notifies_invalidated_session' (4065923) panicked at crates/server/tests/auth_lifecycle.rs:619:5:
failed logout lost invalidation notification
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    failed_logout_still_notifies_invalidated_session

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 15 filtered out; finished in 0.94s

error: test failed, to rerun pass `-p sodashitsu-server --test auth_lifecycle`
```

### negative-unpolled-guard-r2.txt

```text
   Compiling sodashitsu-server v0.1.0 (/workspaces/sodashiitsu-rust/crates/server)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.56s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-server/6c31790dfff36abe/out/sodashitsu_server-6c31790dfff36abe)

running 1 test
test auth::worker::tests::dropping_unpolled_worker_invalidates_owned_authority ... FAILED

failures:

---- auth::worker::tests::dropping_unpolled_worker_invalidates_owned_authority stdout ----

thread 'auth::worker::tests::dropping_unpolled_worker_invalidates_owned_authority' (4066481) panicked at crates/server/src/auth/worker.rs:523:9:
unpolled worker drop retained authority without invalidation
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    auth::worker::tests::dropping_unpolled_worker_invalidates_owned_authority

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 1 filtered out; finished in 0.00s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```
