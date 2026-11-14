# テスト結果: JSON値と拡張応答

## 実行したもの
- `cargo test --workspace --all-features --locked`: 156 passed / 0 failed / 0 ignored（compile-fail2を含む）。workspace-tests.txtに生出力。
- `cargo fmt --all --check`、`cargo clippy --workspace --all-targets --all-features --locked -- -D warnings`、default workspace build、all-features release build: pass。
- 原典oracleの再採取: 数値4119/文字列47/container143/deep10/応答90/通知9、fixture全bytes一致。oracle-regeneration.jsonにhash/command。参照HEAD固定、tracked変更なし。
- optional ryu-js1.0.3（Apache-2.0 OR BSL-1.0/MSRV1.71、normal依存なし）。default std-only依存維持。

## 受け入れ基準ごとの判定
- AC1: pass — scalar f64 bits/JSON bytes/UTF16/key順/duplicate/arrayと原典deep131072までを比較。Rust追加500000段はstack/資源検証で原典同値の主張ではない。
- AC2: pass — 原典AST body無変更/type erasure由来のresponse90/notification9。idなし/undefined/null、有限id/UTF16、business/例外分類のwire結果とLFを確認。
- AC3: pass — input/output/scratch/workのexact境界と1不足、wide12000、expansion、deep/drop、不正JSONを確認。超過時はfixed errorでpartialを公開せず、所有capacity課金は全RSS上限とは扱わない。replyの5MiB値とshared work/output/frame上限も確認。
- AC4: pass — Node/nativeのlimited process→decoder→borrowed params→reply→Required Outbox→実stdinで90ケースと予算失敗/不正行/reset、終了を確認。独立taskcheck3件/crossは0、最終reviewは別contextで実施。

## 失敗の証跡
このtestラウンドでは失敗が発生していない。coding中の初回T4コンパイルは存在しないfixture helper名from_textをFrom実装に訂正し、release往復に成功（製品回帰修正ではない）。T1の件数assert訂正はreview.md参照。

## 起動確認（smoke）
committed product HEAD d0e73b3を作業フォルダ外のdetached worktreeで実行。root設定はfinallyで元bytesへ復旧。external-smoke-env.jsonとexternal-smoke.txtを参照。

```
smoke: 20261114-extension-json-boundary
$ cd /tmp/soda-json-external-e6xapb12/worktree && ./scripts/smoke
smoke: release CLI file/hex, raw bytes, UTF-8/BOM and error contracts passed (9 invocations)
$ cd /tmp/soda-json-external-e6xapb12/worktree && ./scripts/smoke --lines
smoke: release line CLI, UTF-8/BOM, partial EOF and 4 MiB bounds passed (9 invocations)
$ cd /tmp/soda-json-external-e6xapb12/worktree && ./scripts/smoke --process
process smoke: 2 explicit runtimes, UTF-8, stderr and EOF cleanup passed
$ cd /tmp/soda-json-external-e6xapb12/worktree && ./scripts/smoke --launch
launch smoke: native, Node PATH resolution and legacy shell; environment, argv, NDJSON and EOF passed
launch smoke: native, Node PATH resolution and legacy shell; environment, argv, NDJSON and EOF passed
explicit custom runtime executed: True
$ cd /tmp/soda-json-external-e6xapb12/worktree && ./scripts/smoke --flow
flow smoke: 2 explicit runtimes, bounded queue, 600 notifications, dropped counts and EOF passed
$ cd /tmp/soda-json-external-e6xapb12/worktree && ./scripts/smoke --contracts
contracts: structure/manifest links/synthetic inputs passed (578 rows, 1140 cases)
performance protocol/corpus: regeneration matches
$ cd /tmp/soda-json-external-e6xapb12/worktree && ./scripts/smoke --requests
request smoke: 2 explicit runtimes, UTF8/length/JSON/UTF16/reset/sticky-stop and cleanup passed
$ cd /tmp/soda-json-external-e6xapb12/worktree && ./scripts/smoke --input
input smoke: 2 explicit runtimes, real line pacing, UTF8/sanitized/tail logs, EOF and stop during rate wait passed
$ cd /tmp/soda-json-external-e6xapb12/worktree && ./scripts/smoke --persist
persistence_smoke: read/lock/replace/cancel/pending/cleanup passed
persistence_smoke: release two-process read/modify/write passed
$ cd /tmp/soda-json-external-e6xapb12/worktree && ./scripts/smoke --config
config smoke: user/project/root/digest/approve/deny/revoke/disabled/reload/future preservation passed; no extension executed
$ cd /tmp/soda-json-external-e6xapb12/worktree && ./scripts/smoke --json-boundary
JSON boundary smoke: 2 explicit runtimes, 90 replies/notifications, budget failure, bad-line reset, LF and cleanup passed
smoke: pass (exit 0, 11 本)
```

## 未検証の穴（skip / 環境不足）
- Linux x86_64/WSL2で検証。Windows/macOS実機、OS全体RSS/CPUのformal比較、稼働中基盤への適用は未実施。
- fixture dispatcherはcontrollerではない。製品の承認/disabled再確認・scope/runId/epoch・bounded worker・service routing/restartは後続。getter/proxy/toJSON/循環等のJS実行環境は提供しない。
