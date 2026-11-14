# テスト結果: 拡張の流量制御

## 実行したもの
- cargo fmt --all --check: pass。
- cargo clippy --workspace --all-features --all-targets --locked -- -D warnings: pass。
- cargo test --workspace --all-features --locked: 48 passed / 0 failed / 0 ignored（既存37、新規11）。raw出力はchecks-output.txt。
- cargo build --release --locked: pass（既定feature）。test-supportのnative fixture/全examples release buildもpass。
- T1 targeted: rate 3tests、T2 targeted: outbox 8tests、T3実Node/native smoke pass。

## 受け入れ基準ごとの判定
- AC1: pass — 原典から実行した8trace×220操作のbucket結果を比較し、burst/refill/refund/逆行/借入待機を確認。0rateは拒否。
- AC2: pass — 原典queue4traceを照合し、全操作後に512行/8MiBを検証。UTF8+LF、exact capacity、marker再破棄のcount回収、oversize coalesceの安全な差分を個別テスト。
- AC3: pass — Required満杯はsticky StopRequired、droppable破棄、front保持/ack、実echo子への600通知と破棄countの総和を確認。上位pump/controllerは後続である。
- AC4: test範囲pass — タスク別local commits 0a28aa5/50ebf8e/ccb1496、途中pushなし。全チェックと隔離smokeを実施。最終独立reviewは後工程で記録する。

## 失敗の証跡
通常のtest工程では失敗なし。T2独立点検で発見したString余剰capacityの修正について、修正moduleだけ旧版へ戻したnegative controlは下記の通り失敗した。固定moduleをbyte一致で復元し成功した。

```text
$ /home/asaomaro/.cargo/bin/cargo test -p sodashitsu-extension-host --test flow_outbox queue_does_not_retain_unused_string_capacity --locked
   Compiling sodashitsu-extension-host v0.1.0 (/workspaces/sodashiitsu-rust/crates/extension-host)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.49s
     Running tests/flow_outbox.rs (target/debug/build/sodashitsu-extension-host/f45659a12061b5f5/out/flow_outbox-f45659a12061b5f5)

running 1 test
test queue_does_not_retain_unused_string_capacity ... FAILED

failures:

---- queue_does_not_retain_unused_string_capacity stdout ----

thread 'queue_does_not_retain_unused_string_capacity' (801380) panicked at crates/extension-host/tests/flow_outbox.rs:171:5:
retained excess allocation: 16777216
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    queue_does_not_retain_unused_string_capacity

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 6 filtered out; finished in 0.00s

error: test failed, to rerun pass `-p sodashitsu-extension-host --test flow_outbox`
```

```text
$ /home/asaomaro/.cargo/bin/cargo test -p sodashitsu-extension-host --test flow_outbox queue_does_not_retain_unused_string_capacity --locked
   Compiling sodashitsu-extension-host v0.1.0 (/workspaces/sodashiitsu-rust/crates/extension-host)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.41s
     Running tests/flow_outbox.rs (target/debug/build/sodashitsu-extension-host/f45659a12061b5f5/out/flow_outbox-f45659a12061b5f5)

running 1 test
test queue_does_not_retain_unused_string_capacity ... ok

test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 6 filtered out; finished in 0.00s

Restored SHA256: e157975e8a245561c717dd30200e65d1a286caf5714ec9a4585d58da5567de31
```

## 起動確認（smoke）
製品差分のないcommit ccb1496を作業フォルダ外detached worktreeへcheckout。主作業CLIでmetricsを記録し、configの一時cd修正はbyte一致で復元。原出力/環境はsmoke-output.txt/smoke-environment.json。

```text
smoke: 20261114-extension-flow-control
$ cd /tmp/soda-flow-smoke-worktree-ms80f6xk/worktree && ./scripts/smoke
smoke: release CLI file/hex, raw bytes, UTF-8/BOM and error contracts passed (9 invocations)
$ cd /tmp/soda-flow-smoke-worktree-ms80f6xk/worktree && ./scripts/smoke --lines
smoke: release line CLI, UTF-8/BOM, partial EOF and 4 MiB bounds passed (9 invocations)
$ cd /tmp/soda-flow-smoke-worktree-ms80f6xk/worktree && ./scripts/smoke --process
process smoke: 2 explicit runtimes, UTF-8, stderr and EOF cleanup passed
$ cd /tmp/soda-flow-smoke-worktree-ms80f6xk/worktree && ./scripts/smoke --launch
launch smoke: native, Node PATH resolution and legacy shell; environment, argv, NDJSON and EOF passed
launch smoke: native, Node PATH resolution and legacy shell; environment, argv, NDJSON and EOF passed
explicit custom runtime executed: True
$ cd /tmp/soda-flow-smoke-worktree-ms80f6xk/worktree && ./scripts/smoke --flow
flow smoke: 2 explicit runtimes, bounded queue, 600 notifications, dropped counts and EOF passed
smoke: pass (exit 0, 5 本)
```

## 未検証の穴（skip / 環境不足）
- 自動テストignore/skipは0。Windows/macOS/musl実機は未検証。pure moduleはstdだが、今回の実process検証はLinuxのみ。
- bucketsは同期API。受信pumpのrate/timer/全拡張共有bucketの結線、JSON routing/承認/scope/restart、stderrログ整形は後続。
- Outbox8MiBとtransport stdin8MiBは独立予約。合計16MiB+overhead/作業bufferを実RAM上限や性能目標達成とは扱わない。
- 非負u64 ms/u32量以外のJS任意入力（NaN/負の課金等）は受け付けないAPIにした。極端な285千年以上の時刻精度についてJS全域互換は主張しない。
- 旧coalesce上限超過は再現せずDropped/旧値維持とする。一般JSON/認証はこのqueueで検査しない。OS sandboxではない。
- 他製品領域/server/TUI/desktopの移植、正式性能、実環境切替は未実施。人間reviewは未実施。

## 最終判定
AC1–AC4 pass（限定範囲）。独立最終review指摘0件、人間review未実施。元repo/live状態は変更しないまま継続。
