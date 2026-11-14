# テスト結果: 共通persist

## 実行したもの
- fmt --all --check、clippy --workspace --all-features --all-targets --locked --offline -- -D warnings: pass。
- cargo test --workspace --all-features --locked --offline: **121 passed / 0 failed / 0 ignored**（compile-fail 2を含む）。workspace-tests.txtに全生出力。未deliverのconfig-approval純粋modelもworkspace内のため試験対象に含むが、そのworkを完了扱いにしない。
- workspace no-default-features build / release --locked --offline build: pass。persistのnormal dependency treeは自身のみ。
- 03b2f87の外部detached worktreeで全9smoke pass。root configはbyte一致復元。条件external-smoke-env.json、生出力external-smoke.txt。
- 参照HEAD176b20258b2082fa92b70abebc07e08e3023caef/tracked cleanを主担当が確認。source/live/stateに変更なし。

## 受け入れ基準ごとの判定
- AC1: pass — same-fd/path差替、missing errno/redaction、NOFOLLOW symlink、directory/FIFO拒否、owner不一致/mode/size、注入ShortReaderのEINTR/短読/growth、limit+1 overflow。handleのContext借用はcompile-fail。
- AC2: pass — 共有2slotでholder/contender、1slot時追加PoolFull、取消/drop/期限でも実完了までslot/writer保持、retry通知で取消、panic固定error、終了済runtimeで開始前callback破棄とWorkerLost/guard解放。FS syscall自体の強制中断は主張しない。
- AC3: pass — prepare中は旧対象、replace後完全bytes/file0600、prepare gate→取消→commit拒否と対象不変、実rename権取得直後gate→期限→PendingWrite→成功。parent/data identity差替、rename error Unknown、rename後cleanup失敗Replaced、二度目commit拒否を確認。原典atomicTimeoutProbeの遅延窓を新APIで再現し、取消後renameを防ぐ。
- AC4: pass — owner検査の注入metadata、mark/identity/mode喪失時の拒否と相手lock保持、stale二重検査、active flock保護、lease parent/target照合、取消時release、crashした実processのlock回収。実二peer各12回更新で24を保存。
- AC5: pass — release APIとrelease二process fixture、外部9smoke、taskcheck T1–T4（T1 must1/T2 should1は修正/再点検0、T3/T4は0）、cross0。最終独立reviewは次工程。

## 失敗の証跡
正式test工程は失敗なし。coding中のT1点検でdeadline確認→CASの競合、T2点検で開始済syscall後の取消確認不足を修正した。以下はfixだけを戻した負対照の全生出力。byte一致復旧して合格はt1-tests.txt/t2-tests.txtと最終workspace-tests.txt。

### negative-commit-deadline.txt

```text
   Compiling sodashitsu-persist v0.1.0 (/workspaces/sodashiitsu-rust/crates/persist)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.99s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-persist/8de548a1685bd0b9/out/sodashitsu_persist-8de548a1685bd0b9)

running 1 test
test operation::tests::claim_rechecks_deadline_inside_serialized_transition ... FAILED

failures:

---- operation::tests::claim_rechecks_deadline_inside_serialized_transition stdout ----

thread 'operation::tests::claim_rechecks_deadline_inside_serialized_transition' (1339758) panicked at crates/persist/src/operation.rs:559:39:
called `Result::unwrap_err()` on an `Ok` value: ()
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    operation::tests::claim_rechecks_deadline_inside_serialized_transition

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 7 filtered out; finished in 0.00s

error: test failed, to rerun pass `-p sodashitsu-persist --lib`
```

### negative-file-cancel.txt

```text
   Compiling sodashitsu-persist v0.1.0 (/workspaces/sodashiitsu-rust/crates/persist)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.92s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-persist/0a0775da048f3636/out/sodashitsu_persist-0a0775da048f3636)

running 1 test
test file::tests::canceled_after_open_does_not_begin_stat ... FAILED

failures:

---- file::tests::canceled_after_open_does_not_begin_stat stdout ----

thread 'file::tests::canceled_after_open_does_not_begin_stat' (1365635) panicked at crates/persist/src/file.rs:420:9:
assertion `left == right` failed
  left: None
 right: Some(Cancelled)
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    file::tests::canceled_after_open_does_not_begin_stat

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 9 filtered out; finished in 0.00s

error: test failed, to rerun pass `-p sodashitsu-persist --lib`
```

## 起動確認（smoke）

```text
smoke: 20261114-secure-file-transactions
$ cd /tmp/soda-persist-external-6sg919_8/worktree && ./scripts/smoke
smoke: release CLI file/hex, raw bytes, UTF-8/BOM and error contracts passed (9 invocations)
$ cd /tmp/soda-persist-external-6sg919_8/worktree && ./scripts/smoke --lines
smoke: release line CLI, UTF-8/BOM, partial EOF and 4 MiB bounds passed (9 invocations)
$ cd /tmp/soda-persist-external-6sg919_8/worktree && ./scripts/smoke --process
process smoke: 2 explicit runtimes, UTF-8, stderr and EOF cleanup passed
$ cd /tmp/soda-persist-external-6sg919_8/worktree && ./scripts/smoke --launch
launch smoke: native, Node PATH resolution and legacy shell; environment, argv, NDJSON and EOF passed
launch smoke: native, Node PATH resolution and legacy shell; environment, argv, NDJSON and EOF passed
explicit custom runtime executed: True
$ cd /tmp/soda-persist-external-6sg919_8/worktree && ./scripts/smoke --flow
flow smoke: 2 explicit runtimes, bounded queue, 600 notifications, dropped counts and EOF passed
$ cd /tmp/soda-persist-external-6sg919_8/worktree && ./scripts/smoke --contracts
contracts: structure/manifest links/synthetic inputs passed (578 rows, 1140 cases)
performance protocol/corpus: regeneration matches
$ cd /tmp/soda-persist-external-6sg919_8/worktree && ./scripts/smoke --requests
request smoke: 2 explicit runtimes, UTF8/length/JSON/UTF16/reset/sticky-stop and cleanup passed
$ cd /tmp/soda-persist-external-6sg919_8/worktree && ./scripts/smoke --input
input smoke: 2 explicit runtimes, real line pacing, UTF8/sanitized/tail logs, EOF and stop during rate wait passed
$ cd /tmp/soda-persist-external-6sg919_8/worktree && ./scripts/smoke --persist
persistence_smoke: read/lock/replace/cancel/pending/cleanup passed
persistence_smoke: release two-process read/modify/write passed
smoke: pass (exit 0, 9 本)
```

## 未検証の穴 / 引継ぎ
- Linux x86_64/WSL2 local FS（stat -fの表示ext2/ext3）の試験。他OSのIOは明示Unsupported。Windows/macOS実機、network FS、root/非協調same-UID/旧Node同時writerの全競合は未検証。初回計画停止の切替へ引き継ぐ。
- owner変更は注入metadataで検証、実chown競合は未検証。readのgrowth/short IOは注入Readerを利用。開始済kernel syscallを止められるとは主張しない。
- fsync無し。power-loss durabilityは未保証。timeoutはworker完了ではなく、monitorでcleanupを追う。InProgress/Unknown/Replaced errorは対象を再確認し、起動許可に使わない。
- common layerはJSON/config/approval/起動判断を持たない。後続storeは単一poolを共有し、lease下でread-modify-replace、future版保護/承認digest等を結線する。config-approval T4へ戻す。
