# テスト結果: machine pure core

## 実行したもの
- `cargo fmt -- --check`: 成功。`cargo check -p sodashitsu-machines --offline`: 成功。
- `cargo test -p sodashitsu-machines --offline`: **40 passed / 0 failed / 0 skipped**（catalog9、wire9、flow14、book8）。最終正出力はt3-positive.log。
- `./scripts/smoke --machine-core`: release契約40＋private actual codec process正常1/拒否5。Localの出力はt4-smoke.log。formalは下記のcommitted外部source/独立targetで再検証。
- guard陰性 **29件** = T1 6/T2 9/T3 14。各箇所を個別変異しcompile成功→指定named FAILED/nonzero→元bytes/SHA完全復元。負例のテスト失敗は期待結果でありformal test失敗数へ混ぜない。

## 受け入れ基準ごとの判定（この子のslice）
- AC1: pass（pure slice）— strict現在profile/catalog/operation/ref、通常catalog往復/ID保持、保存effect/取消/結果不明の状態。実StateFiles保存/restartは03-sshと親T6で検証する。
- AC2: pass（pure slice）— strict version/role/caps/36byte header/seq/fragment/EOF/bootstrap、private binary codec往復。不正peerの実SSH接続は02-bridge/03-ssh/親へ。
- AC4: pass（pure slice）— canonical/nil/distinct/collision、owner/runtime/known intent相関、oldboot拒否。actual CallerGrant/remote scope/inputは04-proxy/05-ui/親へ。
- AC6: pass（pure slice）— bounded channels/byte rings/credit/pending ACK/fair writer/control queue/half-close/close/actual settlementを要求するaccountingとBook容量/TTL。actual host stream/job/SSH資源をこのcrateのboolで証明したものではない。
- AC8: pass（pure slice）— capability strict canonical allowlistと専用ResumeToken、host所有/current契約を公開。未実装providerを告知しない。実realm/grant factoryは後続。
- AC9: pass（pure slice）— 29 actual negative、修正2件の独立cross再点検、恒久smoke/committed独立target成功。fresh finalはreview工程で実施する。
- 親のAC3/AC5/AC7/AC10/AC-I1〜I5はこの子で受入しない。実OS/auth/SSH/server/Vue/CLI/利用者操作が必要。

## 失敗の証跡
このformal testラウンドでは失敗していない。coding中の独立点検で2件のClose競合を検出・修正した。旧判定だけに戻した実compile/named regression failureを以下に残す。全negativeのcompile/生失敗出力/復元hashはnegative/t1-results.json、t2-results.json、t3-results.json、t3-simultaneous-results.jsonと各-logに保存。

### early Closed（旧peer_closed条件だけへ戻す）
```text
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.03s
     Running tests/flow.rs (target/debug/build/sodashitsu-machines/9e82859664380f47/out/flow-9e82859664380f47)

running 1 test
test early_closed_ack_waits_real_close_write_and_stream_settlement ... FAILED

failures:

---- early_closed_ack_waits_real_close_write_and_stream_settlement stdout ----

thread 'early_closed_ack_waits_real_close_write_and_stream_settlement' (1249347) panicked at crates/machines/tests/flow.rs:284:26:
called `Result::unwrap()` on an `Err` value: Changed
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    early_closed_ack_waits_real_close_write_and_stream_settlement

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 12 filtered out; finished in 0.00s

error: test failed, to rerun pass `-p sodashitsu-machines --test flow`
```

### simultaneous Close（旧release条件だけへ戻す）
```text
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.03s
     Running tests/flow.rs (target/debug/build/sodashitsu-machines/9e82859664380f47/out/flow-9e82859664380f47)

running 1 test
test simultaneous_close_cannot_release_its_unfinished_local_write_or_ack ... FAILED

failures:

---- simultaneous_close_cannot_release_its_unfinished_local_write_or_ack stdout ----

thread 'simultaneous_close_cannot_release_its_unfinished_local_write_or_ack' (1255048) panicked at crates/machines/tests/flow.rs:299:5:
assertion failed: f.release(id(1)).is_err()
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    simultaneous_close_cannot_release_its_unfinished_local_write_or_ack

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 13 filtered out; finished in 0.00s

error: test failed, to rerun pass `-p sodashitsu-machines --test flow`
```

T2のtoken canonical再encode guardだけを外す試行は、base64 decoder自身の拒否が残りテスト成功だった。この試行はnegative29件に数えない（t2-token-canonical.logに生出力）。token一致判定の別変異は指定FAILEDを確認した。最初の通常fixtureの大文字UUID対象/件数到達の誤りもcoding中に訂正し、製品不具合の証拠にはしていない。

## 起動確認（smoke）
- 実source `c97f929a256c3b217babfc5a1ec3cb6559e2c56c`、外部worktree `/tmp/soda-native-live-external-omw5fkrr/worktree`、独立target `/tmp/soda-native-live-external-omw5fkrr/worktree/target`。
- private HOME/TMPDIR/PATH/cwd。root configを今回の外部smokeに一時限定しfinallyで完全復元。全31入口を削除/恒久限定していない。
- config SHA256 `6f126352e15ce3024fcbaf7d3c35abe52f2d9c7e91a4142121f1f8137512b1c7`、external tracked clean=true。46件の実行（契約40/正常process1/意図的拒否process5）すべて期待結果。product sourceに未commit差分無し。
```text
smoke: 20261118-native-machine-connections/01-core
note: 起動確認は work 全体の性質なので、記録は親 20261118-native-machine-connections に刻みます
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && ./scripts/smoke --machine-core

running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s


running 8 tests
........
test result: ok. 8 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s


running 9 tests
.........
test result: ok. 9 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s


running 14 tests
..............
test result: ok. 14 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s


running 9 tests
.........
test result: ok. 9 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s


running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

{"scope": "codec process only; SSH/auth/runtime pending", "positive_processes": 1, "rejection_processes": 5, "private_home_cwd_path": true, "binary_roundtrip_sha256": "b159e1c6026a02780ea7b0d307900fa54785f2a2b5d0ad95567a90c5b660a554"}
smoke: pass (exit 0)
```

## 未検証の穴
- actual SSH→Rust bridge→B OS peer/auth/realm/HTTP-WS、A保存IO/CallerGrant/current scopes、Vue/CLI、二server/remote PTY非停止は02〜05と親T6へ残す。この子のCodec実processはSSH/認証の代用ではない。
- 実第二OS UID process/他OS正式受入/正式PSS CPU/上位残移行は未受入。research F14に従いsameUID実験を別UID拒否済みとしない。
- receiptは有限15分の重複排除・結果観測窓。無限履歴のat-most-onceを約束せず、期限切れ/unknownの自動再送は禁止。hostはactual CallerGrant/current/IO終結を照合する。
