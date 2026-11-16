# テスト結果: actual app runtime / guarded API

## 実行したもの
- `cargo test -p sodashitsu-server --lib`: 176 passed / 0 failed / 0 ignored、t7-positive.log。actual server/session/Hub/private literal NDJSON peerとprovider契約を区別して確認。encoded回帰の追加再実行1件は重複加算しない。
- `cargo test -p sodashitsu-apps`: unit/contract/compilefail合計36 passed / 0 failed / 0 ignored、t7-apps-positive.log。
- 固有件数212。release/scoped再確認・負対照は固有passへ加算しない。全体テストを理由なく二重実行せず、最後の全server176とpure36を正式確認へ再利用する。
- `cargo clippy -p sodashitsu-server --lib -- -D warnings`、workspace/all-target check、`cargo fmt -- --check`: 成功。既存extension_runtime integration fixtureのunused Duration warningはt7-workspace-check.logに残す。
- T1..T7のsingle-policy負対照は6/7/10/12/12/8/11、合計66。指定FAILED・実rebuild・bytes/SHA完全復元は各t*-negative*.logとrestoration JSON。T5の補助foreign局所negativeは他guardでも拒否されてgreenなので成立数へ加算せず、D8/rawに記録した。T7 encoded修正の同一負対照再実行も重複加算しない。

## 受け入れ基準ごとの判定
- AC1: 子runtime範囲pass。実admitted宣言/catalog、scope/project/targets/placement/current revision/digest、構成workerの実grant再確認、inactive理由。利用者のselector画面は05。
- AC2: 子runtime範囲pass。実Hub保存/Source/actual IO reportと無PTY、通常topology迂回防止、actual binding/anchor/run失効。SDK作者が表示する通常restartの全結合は親。
- AC3: runtime producer範囲pass。実display face-to-instance参照/本文/frame/ViewLease回収と通常face保持。完成main/view Vueは05、served Vueとの全結合は親。
- AC4: 子runtime範囲pass。実register/current version、private literal NDJSON作者と実API一度往復/u64/旧版sent結果・foreign run拒否。Rust/Node SDKと実sodactlは04/親で未受入。
- AC5: 子runtime範囲pass。single journal/同ID同intentの既知読取/no replay、実sendとqueueを区別、Full guard契約・期限/取消/target変更/logout/停止・owned保存/cleanupの実effect保持。
- AC6: 子runtime範囲pass。encoded count/byte/depth/node/queue/rate/retention上限、事前認証、型/ID/未知/重複拒否、weak owner/idleタイマー無し/停止join。provider契約closureを実IPC送信、20ms idle sampleを正式CPU測定とは呼ばない。
- AC7: 子単独範囲のtaskcheck/cross/negativeはpass。外部smokeと最終reviewは後述。親全結合のAC全体は未完了。
- AC-I2: runtime producer範囲pass。current revision/実接続/current private runでの選択確定、conflictとknown ID、別session結果非公開・read-only観測。確認dialog/取消/focusは05。
- AC-I1/I3/I4/I5の完成UI受入は本子対象外。親requirementsのcheckboxは変更しない。

## 失敗の証跡
正式testラウンドは失敗0。coding中の初回compile・fixture失敗はt*-initial*.log等へraw保持し、修正済み。T4の旧3fixtureは実grant付き入口へ更新し、製品へ認証bypassを足していない。T7独立R1のencodedルート不一致は固定ルートへ修正、修正前相当の実rebuildで次の指定失敗を確認してからexact復元した。

```
$ /home/asaomaro/.cargo/bin/cargo test -p sodashitsu-server --lib runtime::apps::semantic::tests::http_tests::encoded_action_paths_are_rejected_before_body_collection_and_never_alias_a_fixed_operation_route -- --exact
   Compiling sodashitsu-server v0.1.0 (/workspaces/sodashiitsu-rust/crates/server)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 12.04s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-server/852a28186132c8e6/out/sodashitsu_server-852a28186132c8e6)

running 1 test
test runtime::apps::semantic::tests::http_tests::encoded_action_paths_are_rejected_before_body_collection_and_never_alias_a_fixed_operation_route ... FAILED

failures:

---- runtime::apps::semantic::tests::http_tests::encoded_action_paths_are_rejected_before_body_collection_and_never_alias_a_fixed_operation_route stdout ----

thread 'runtime::apps::semantic::tests::http_tests::encoded_action_paths_are_rejected_before_body_collection_and_never_alias_a_fixed_operation_route' (4105239) panicked at crates/server/src/runtime/apps/semantic/tests/http_tests.rs:498:9:
assertion `left == right` failed
  left: None
 right: Some(404)
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    runtime::apps::semantic::tests::http_tests::encoded_action_paths_are_rejected_before_body_collection_and_never_alias_a_fixed_operation_route

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 175 filtered out; finished in 6.15s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

T4/T7のmust各1はtaskcheck R2指摘0で解消、cross R1指摘0。負対照の意図した失敗を正式testの未解決失敗として数えない。

## 起動確認（smoke）
別committed worktree @4042a50・独立Cargo targetでpure apps36とactual runtime52をrelease pass（固有212へ重複加算しない）。現binaryのprivate state起動/実CLI認証/WS/通常再起動/失効/停止もpass。外部tracked clean、恒久22設定はfinallyでexact bytes/SHA427c19167271f5dfbfc0ac012ab88caff2c37afb1ec0213a3faa8dc8311eb7a2へ復元。external-smoke-env.json参照。

```
smoke: 20261116-native-plugin-applications/03-runtime
note: 起動確認は work 全体の性質なので、記録は親 20261116-native-plugin-applications に刻みます
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && /home/asaomaro/.cargo/bin/cargo test --release --locked --quiet -p sodashitsu-apps

running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s


running 10 tests
..........
test result: ok. 10 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s


running 8 tests
........
test result: ok. 8 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s


running 12 tests
............
test result: ok. 12 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s


running 6 tests
......
test result: ok. 6 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.06s

$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && /home/asaomaro/.cargo/bin/cargo test --release --locked --quiet -p sodashitsu-server --lib runtime::apps

running 52 tests
....................................................
test result: ok. 52 passed; 0 failed; 0 ignored; 0 measured; 124 filtered out; finished in 8.22s

$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && python3 scripts/smoke_server.py target/release/soda target/release/sodactl
native process smoke: serve/ready, CLI+HTTP+WebSocket login/session/state/logout/revocation, no-proxy, private current state, normal restart, offline rotation, duplicate ownership, SIGTERM, crash/restart, invalid nonoverwrite and LAN rejection: pass
smoke: pass (exit 0, 3 本)
```

新app APIの恒久入口は04/05のSDK/CLI/UIが揃った親T6で追加し、全22＋新入口を親で検証する。本子のliteral peerを完成SDK/UIの代用としないため、この段階では恒久全smokeを二重実行しない。

## 未検証の穴
- 04: 現在Rust/Node SDKのstrict DTO/実stdio例、実CLIの対象prefix/JSON/TLS/known read/no replay。
- 05: 実AppClient/accepted owner、main/追加ViewHost、7固定配置、selector/project/確認dialog/keyboard/focusと既存PTY入力の非漏洩。
- 親: 実SDK/native grant/API/CLI/served Vueの全結合、通常restartの現宣言収束、既存全browser/恒久22＋新入口の外部smoke。
- 上位: artifact/task/desktop routing、残業務機能、CLI/TUI全体、native desktop/media/Python、他OS、正式PSS/CPU/latency/配布。未測定を受入済みにしない。
