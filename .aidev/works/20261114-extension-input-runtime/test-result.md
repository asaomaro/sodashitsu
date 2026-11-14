# テスト結果: 拡張入力runtime

## 実行したもの
- fmt --all -- --check、clippy --workspace --all-features --all-targets --locked --offline -- -D warnings: pass。
- cargo test --workspace --all-features --locked --offline: 68 passed / 0 failed / 0 ignored。生出力workspace-tests.txt。T3で変えたfixture/smokeは関連debug/release/外部smokeで確認。製品libraryはこの全体テスト後不変更。
- cargo build --release --locked --offline + test-support release fixture/input_smoke: pass。
- no-default-features normal dependency treeはextension-host自身のみ。
- 原典固定HEAD/tracked clean/2source hash、45trace oracle再採取: 一致。

## 受け入れ基準ごとの判定
- AC1: pass — 共有epoch/合計桶/最小課金/stdout無改行/stderr/行枠を6paused clock testsで検証。実IOで読み取った片を課金し、次readへ待機する。16行/8msのyieldはコードで確認。
- AC2: pass — paused IOのcancel/receiver閉鎖、packetのpermit保持と解放。実Node/nativeの非改行floodを長いrate待機中にstopし、期限内のleader回収とbuffer boundsを確認。EOFとstopの両経路を試験。
- AC3: pass — 原典45trace全stepのUTF16units/dropped一致。上限/EOF後入力拒否、300長行による200行ring境界、Debug redactionを確認。
- AC4: pass — 隔離8smoke、taskcheck T1/T2 0件、cross should1は修正/再点検0件。最終reviewは次工程。

## 失敗の証跡
test工程は失敗なし。coding初回の標準UTF8 decoderはED A0の出力時点が異なるため原典StringDecoderの未完保留へ変更した。compileのborrow lifetimeもIO policy所有へ修正。crossで起動確認のconsumer遅延による誤失敗を検出しhandshakeへ修正した。下記はfixだけを戻し再buildした負対照と、byte一致復元/rebuild後の実結果。

```text

thread 'main' (1092000) panicked at crates/extension-host/examples/input_smoke.rs:69:9:
line rate was bypassed
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
process smoke failed

$ revert only handshake fix, rebuild and run delayed-consumer smoke
   Compiling sodashitsu-extension-host v0.1.0 (/workspaces/sodashiitsu-rust/crates/extension-host)
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 0.41s

thread 'main' (1093977) panicked at crates/extension-host/examples/input_smoke.rs:69:9:
line rate was bypassed
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
process smoke failed
exit=1
restored fixed sources byte-for-byte; hashes: {"crates/extension-host/examples/input_smoke.rs": "0cef15d2689461d11ff551527928360a437abbc7b26157c98cb4302627bd8419", "crates/extension-host/src/bin/fixture.rs": "fd9c61c99719b4696216cdc15794a628e9fd1d089d2719c6c844b06762131bd5", "fixtures/process/input.mjs": "c45628ea8f26c3a891817339c5bd45b44205fc29109048a4a9bbb69398e0192f"}
   Compiling sodashitsu-extension-host v0.1.0 (/workspaces/sodashiitsu-rust/crates/extension-host)
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 0.37s
input smoke: 2 explicit runtimes, real line pacing, UTF8/sanitized/tail logs, EOF and cleanup passed
```

## 起動確認（smoke）
実装895d1b5を外部worktreeで実行。configはbyte一致復元、条件はexternal-smoke-env.json。

```text
smoke: 20261114-extension-input-runtime
$ cd /tmp/soda-input-smoke-b5kqhess/worktree && ./scripts/smoke
smoke: release CLI file/hex, raw bytes, UTF-8/BOM and error contracts passed (9 invocations)
$ cd /tmp/soda-input-smoke-b5kqhess/worktree && ./scripts/smoke --lines
smoke: release line CLI, UTF-8/BOM, partial EOF and 4 MiB bounds passed (9 invocations)
$ cd /tmp/soda-input-smoke-b5kqhess/worktree && ./scripts/smoke --process
process smoke: 2 explicit runtimes, UTF-8, stderr and EOF cleanup passed
$ cd /tmp/soda-input-smoke-b5kqhess/worktree && ./scripts/smoke --launch
launch smoke: native, Node PATH resolution and legacy shell; environment, argv, NDJSON and EOF passed
launch smoke: native, Node PATH resolution and legacy shell; environment, argv, NDJSON and EOF passed
explicit custom runtime executed: True
$ cd /tmp/soda-input-smoke-b5kqhess/worktree && ./scripts/smoke --flow
flow smoke: 2 explicit runtimes, bounded queue, 600 notifications, dropped counts and EOF passed
$ cd /tmp/soda-input-smoke-b5kqhess/worktree && ./scripts/smoke --contracts
contracts: structure/manifest links/synthetic inputs passed (578 rows, 1140 cases)
performance protocol/corpus: regeneration matches
$ cd /tmp/soda-input-smoke-b5kqhess/worktree && ./scripts/smoke --requests
request smoke: 2 explicit runtimes, UTF8/length/JSON/UTF16/reset/sticky-stop and cleanup passed
$ cd /tmp/soda-input-smoke-b5kqhess/worktree && ./scripts/smoke --input
input smoke: 2 explicit runtimes, real line pacing, UTF8/sanitized/tail logs, EOF and stop during rate wait passed
smoke: pass (exit 0, 8 本)
```

## 未検証の穴
上位hostの登録/承認/scope/routing/params正規化/restart、原環境適用、Windows/macOS backend、全製品とformal性能。lowlevel spawnはrate無指定で、将来hostはspawn_limited+standard/sharedを選ぶ必要がある。ログsnapshotはUTF16でJSON表示境界は後続。200ms drainで読み残る場合のio_drained=falseを無視して完全回収としない。人間review/pushは未実施。
