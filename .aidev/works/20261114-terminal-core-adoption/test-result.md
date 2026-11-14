# テスト結果: terminal core adoption

## 実行したもの
- cargo fmt -- --check: pass。virtual workspace全memberを対象、固定外部crateはhash監査。
- cargo clippy --workspace --all-features --all-targets --locked -- -D warnings: pass。
- cargo test --workspace --all-features --locked: 217 passed / 0 failed / 0 ignored（42 suites、compile-fail doctest2を含む）。workspace-tests.txt。
- cargo check --workspace --locked: pass。
- cargo build --workspace --all-features --all-targets --release --locked: pass（1m12s）。
- terminal単体11tests: oracle47case×2profile/split/native全buffer/history checkpoint、全scalar幅、予算/Poisoned/owned-output異常系。t5-tests.txt。
- rootが原典12file/owned kernel全27fileのhashと固定oracle/widths全byte再採取を照合。evidence/final-provenance.json。

## 受け入れ基準ごとの判定
- AC1: pass — frozen HEAD/source hash、47case/34path/2width profileを全byte再採取一致。
- AC2: pass — 実Rust Session/write/resize/view/checkpoint/restore/reset/native response boundary。無期限live/原典ANSI snapshotは対象外として明示。
- AC3: pass（段階範囲）— 2profile各38caseのactive projection一致、残り9caseのfield差を固定検出。原典との全履歴/ANSI/metadata/images互換は未成立台帳へ。
- AC4: pass — dependency/license/3hook/finite inputとOS未検証を文書化。親T3は未完了。
- AC5: pass — workspace checks/外部worktree全13smoke成功。
- AC6: pass — doccheck/T2–T4/crossおよび独立最終review R1指摘0。

## 失敗の証跡
本test工程で製品コードの機能テスト失敗は無い。初回cargo fmt --all -- --checkはworkspace外の固定path dependencyにも再帰し、upstream様式との差を報告した。全生出力3839行はworkspace-fmt.txtに保存（変更していない原典様式を維持）。適切なworkspace-target commandへ変更してpass。D4参照。testのcoding差し戻しは不要。

回帰防止のfix-only負対照は実行済み。下の生出力は実際にfixだけを外して再ビルドしたtestの失敗である。各々exact bytes/hashを復旧し、同じtestと全terminal testsを再実行してpass（evidence/t4-negative-controls.json）。

```text
   Compiling sodashitsu-terminal v0.1.0 (/workspaces/sodashiitsu-rust/crates/terminal)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.58s
     Running tests/session.rs (target/debug/build/sodashitsu-terminal/9c8e3aaf9f80af13/out/session-9c8e3aaf9f80af13)

running 1 test
test projection_rejects_shared_link_amplification_without_changing_state ... FAILED

failures:

---- projection_rejects_shared_link_amplification_without_changing_state stdout ----

thread 'projection_rejects_shared_link_amplification_without_changing_state' (2471945) panicked at crates/terminal/tests/session.rs:162:5:
assertion failed: matches!(s.view().projection(), Err(Error::ObservationBudget))
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    projection_rejects_shared_link_amplification_without_changing_state

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 5 filtered out; finished in 0.01s

error: test failed, to rerun pass `-p sodashitsu-terminal --test session`
```

```text
   Compiling sodashitsu-terminal v0.1.0 (/workspaces/sodashiitsu-rust/crates/terminal)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.56s
     Running tests/session.rs (target/debug/build/sodashitsu-terminal/9c8e3aaf9f80af13/out/session-9c8e3aaf9f80af13)

running 1 test
test restore_drains_replay_replies_and_reinstates_only_pending_responses ... FAILED

failures:

---- restore_drains_replay_replies_and_reinstates_only_pending_responses stdout ----

thread 'restore_drains_replay_replies_and_reinstates_only_pending_responses' (2472165) panicked at crates/terminal/tests/session.rs:137:54:
called `Result::unwrap()` on an `Err` value: Poisoned
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    restore_drains_replay_replies_and_reinstates_only_pending_responses

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 5 filtered out; finished in 0.00s

error: test failed, to rerun pass `-p sodashitsu-terminal --test session`
```

## 起動確認（smoke）
committed HEAD1d7a543を作業フォルダ外のdetached worktreeで検証。root configはfinallyでexact bytes復旧、worktreeは削除していない。evidence/external-smoke-env.json。

```text
smoke: 20261114-terminal-core-adoption
$ cd /tmp/soda-terminal-external-z_wgris1/worktree && ./scripts/smoke
smoke: release CLI file/hex, raw bytes, UTF-8/BOM and error contracts passed (9 invocations)
$ cd /tmp/soda-terminal-external-z_wgris1/worktree && ./scripts/smoke --lines
smoke: release line CLI, UTF-8/BOM, partial EOF and 4 MiB bounds passed (9 invocations)
$ cd /tmp/soda-terminal-external-z_wgris1/worktree && ./scripts/smoke --process
process smoke: 2 explicit runtimes, UTF-8, stderr and EOF cleanup passed
$ cd /tmp/soda-terminal-external-z_wgris1/worktree && ./scripts/smoke --launch
launch smoke: native, Node PATH resolution and legacy shell; environment, argv, NDJSON and EOF passed
launch smoke: native, Node PATH resolution and legacy shell; environment, argv, NDJSON and EOF passed
explicit custom runtime executed: True
$ cd /tmp/soda-terminal-external-z_wgris1/worktree && ./scripts/smoke --flow
flow smoke: 2 explicit runtimes, bounded queue, 600 notifications, dropped counts and EOF passed
$ cd /tmp/soda-terminal-external-z_wgris1/worktree && ./scripts/smoke --contracts
contracts: structure/manifest links/synthetic inputs passed (578 rows, 1140 cases)
performance protocol/corpus: regeneration matches
$ cd /tmp/soda-terminal-external-z_wgris1/worktree && ./scripts/smoke --requests
request smoke: 2 explicit runtimes, UTF8/length/JSON/UTF16/reset/sticky-stop and cleanup passed
$ cd /tmp/soda-terminal-external-z_wgris1/worktree && ./scripts/smoke --input
input smoke: 2 explicit runtimes, real line pacing, UTF8/sanitized/tail logs, EOF and stop during rate wait passed
$ cd /tmp/soda-terminal-external-z_wgris1/worktree && ./scripts/smoke --persist
persistence_smoke: read/lock/replace/cancel/pending/cleanup passed
persistence_smoke: release two-process read/modify/write passed
$ cd /tmp/soda-terminal-external-z_wgris1/worktree && ./scripts/smoke --config
config smoke: user/project/root/digest/approve/deny/revoke/disabled/reload/future preservation passed; no extension executed
$ cd /tmp/soda-terminal-external-z_wgris1/worktree && ./scripts/smoke --json-boundary
JSON boundary smoke: 2 explicit runtimes, 90 replies/notifications, budget failure, bad-line reset, LF and cleanup passed
$ cd /tmp/soda-terminal-external-z_wgris1/worktree && ./scripts/smoke --controller
controller smoke: 2 explicit runtimes; hello, panes, features, errors, restart, screen-only disable and shutdown passed
$ cd /tmp/soda-terminal-external-z_wgris1/worktree && ./scripts/smoke --terminal
terminal smoke: 2 width profiles, buffers/history, resize, checkpoint/replay, reset; native diagnostics only
smoke: pass (exit 0, 13 本)
```

## 未検証の穴
原典の全ANSI snapshot/history、metadata/query互換、reverse-wrap/blink/overline、画像/GUI/clipboard等、連続live session/PTY/OS実機/製品統合・正式性能は未完了。有限入力Sessionを製品paneへ接続しない。新しい機能廃止や製品制限の承認として扱わない。remote未設定のためpush/PRなし、タスクlocal履歴維持、人間レビュー未実施。
