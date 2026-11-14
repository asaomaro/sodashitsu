# テスト結果: 拡張要求decoder

## 実行したもの
- cargo fmt --all -- --check、clippy --workspace --all-features --all-targets --locked --offline -- -D warnings: pass。
- cargo test --workspace --all-features --locked --offline: 59 passed / 0 failed / 0 ignored。生出力 workspace-tests.txt。
- cargo build --release --locked --offline: pass。test-support releaseのnative fixture/request_smokeも起動確認でbuild。
- protocol/extension-hostのno-default-features normal treeは各crate自身だけ。既定にserde/Tokioの依存なし。
- 原典2source hash/固定HEAD/tracked clean、oracle再採取のbyte一致: pass。

## 受け入れ基準ごとの判定
- AC1: pass — 原典85ケース、成功/エラー、UTF16、f64 bits、params有無が一致。
- AC2: pass — 32,768階層、lone surrogate/overflow、raw借用pointer、UTF16境界と巨大文字列を検証。JS値の正規化は対象外と明記。
- AC3: pass — 原典4traceの全stepを照合。handler前resetとsticky停止を追加試験。
- AC4: pass — Node/native実process、関連taskcheck/cross指摘0、全体59testsと隔離7smoke合格。最終独立reviewは次工程で実施。

## 失敗の証跡
test工程では失敗なし。coding初回ではbad_linesのusize/u32不一致をcompileで修正、テストharnessのoracle field名units→utf16とtoo_longのbytes省略を修正してから全件合格。これらは未完成実装中の修正で、製品退行の修正ではない。

## 起動確認（smoke）
製品実装commit9382875を外部worktreeへcheckout。configは実行後byte一致復元。条件はexternal-smoke-env.json。

```text
smoke: 20261114-extension-request-decoder
$ cd /tmp/soda-requests-smoke-vocgq0o3/worktree && ./scripts/smoke
smoke: release CLI file/hex, raw bytes, UTF-8/BOM and error contracts passed (9 invocations)
$ cd /tmp/soda-requests-smoke-vocgq0o3/worktree && ./scripts/smoke --lines
smoke: release line CLI, UTF-8/BOM, partial EOF and 4 MiB bounds passed (9 invocations)
$ cd /tmp/soda-requests-smoke-vocgq0o3/worktree && ./scripts/smoke --process
process smoke: 2 explicit runtimes, UTF-8, stderr and EOF cleanup passed
$ cd /tmp/soda-requests-smoke-vocgq0o3/worktree && ./scripts/smoke --launch
launch smoke: native, Node PATH resolution and legacy shell; environment, argv, NDJSON and EOF passed
launch smoke: native, Node PATH resolution and legacy shell; environment, argv, NDJSON and EOF passed
explicit custom runtime executed: True
$ cd /tmp/soda-requests-smoke-vocgq0o3/worktree && ./scripts/smoke --flow
flow smoke: 2 explicit runtimes, bounded queue, 600 notifications, dropped counts and EOF passed
$ cd /tmp/soda-requests-smoke-vocgq0o3/worktree && ./scripts/smoke --contracts
contracts: structure/manifest links/synthetic inputs passed (578 rows, 1140 cases)
performance protocol/corpus: regeneration matches
$ cd /tmp/soda-requests-smoke-vocgq0o3/worktree && ./scripts/smoke --requests
request smoke: 2 explicit runtimes, UTF8/length/JSON/UTF16/reset/sticky-stop and cleanup passed
smoke: pass (exit 0, 7 本)
```

## 未検証の穴
Windows/macOS process backend、実登録/承認/scope、method schema/routing、params正規化、非同期rate pump/restart/logs、製品server/TUI/desktop、formal性能は後続。人間review/remote push未実施。実smokeはfixture用で既存server/stateを変更しない。
