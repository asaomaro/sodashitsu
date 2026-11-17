# テスト結果: current Rust/Node SDKとsemantic CLI

## 実行したもの
- Rust SDK `cargo test -p sodashitsu-extension-sdk --all-targets`: 36 passed / 0 failed / 0 ignored、review-rust-all-positive.log。正式review R1修正後の全SDKを確認し、以前の34/35やscoped再実行を加算しない。
- Node24.22.2/26.13.1各`node --test packages/extension-sdk/tests/*.test.mjs`: 48 passed / 0 failed / 0 skipped、cross-node24/26-positive.log（t2の47にcross回帰1を追加）。実native codec peerをSODA_NODE_CODEC_BINで指定する。別Node版の同じ試験を重複加算しない。
- `cargo test -p sodactl`: 52 passed / 0 failed / 0 ignored、t4-final-cli-positive.log。既存local package/認証CLI含む。最終known読取修正後の全CLIを再確認したため、T3の40やT4前回51は固有数へ足さない。
- Rust/Nodeの実app例をprivate literal NDJSON peerで各1契約、合計2unique。登録actual key/version・main/UUID panel/band・visible/semantic共通increment・u64 echo/result・入力不正・別run・表示旧version・current pane removal/EOFを確認。Node24/26と復元後の同じ実行は水増ししない。
- literal HTTPS endpoint＋実CLI1契約（t4-final-tls-positive.log）。正規owned CA/hostname・誤CA/不明CA/別hostname・unsafe/invalid/oversized CA、fixed ID/outcome保持、実送信1件を確認。
- 合計36+48+52+2+1=139unique passed、未解決failed0、runner skip0。型strict、各scoped clippy -Dwarnings、workspacealltarget check、fmt check成功。workspacecheckの既存extension_runtime unused Duration warningはraw保持する。
- selected single-policy negativeはT1=3/T2=4/T3=3/T4=7/cross=3/review修正=1、合計21。実rebuildまたは実Node transform/指定FAILED/bytes SHA exact復元をraw/restorationへ保持。T4known-readのbefore-fix再実行、T1fixture起因greenは成功数へ含めない。

## 受け入れ基準ごとの判定
- AC1: SDK作者producer範囲pass。current actual key/run/version/current instanceを例がconsume、主/追加名の現在値と共通display.set。catalog/selector/Vue操作と実scope全結合は05/親。
- AC4: 子consumer範囲pass。Rust/Node strict同型AppCallとu64、実stdio作者例、CLI一意prefix/instance参照/実cookie/TLS/API契約・schema/result_json文字列と不正target/結果相関。実author AuthorityからAPI/CLI/servedVueまでの全結合は親へ残す。
- AC5: 子consumer範囲pass。CLI一度call/ID保持/通信断・timeout→明示known read/no replay、known read失敗でも参照先unknown。SDK既存IO owner/取消/EOF回帰を保持。server側journal/失効と実作者との全結合は親。
- AC6: 子範囲pass。DTO/params/schema/result/raw bodyのbyte/depth/node/数、native duplicate/未知/ID/型、immutable Node accessorのgetter/proxy非実行、診断非漏洩・no proxy/redirect/retry・本文過大時の実closeを確認。OS heap/CPU保証ではない。
- AC7: 重要4taskcheck（T4R1must1修正R2=0）/21negativeはpass。cross/外部smoke/fresh finalは後述。新app恒久入口と全22+結合は05準備後の親で受入する。
- UI12ACの全体完了を本子の契約試験で代替せず、親requirementsは未完了を維持する。

## 失敗の証跡
正式testラウンドでは失敗0。codingでT4 R1 must1を確認した実CLI回帰の修正前raw（修正後は再pass、negative exact復元あり）。

```
   Compiling sodactl v0.1.0 (/workspaces/sodashiitsu-rust/crates/sodactl)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.58s
     Running tests/plugin_operations.rs (target/debug/build/sodactl/dbfbdfe6868048d7/out/plugin_operations-dbfbdfe6868048d7)

running 1 test
test known_read_failure_never_claims_the_referenced_operation_was_not_executed ... FAILED

failures:

---- known_read_failure_never_claims_the_referenced_operation_was_not_executed stdout ----

thread 'known_read_failure_never_claims_the_referenced_operation_was_not_executed' (46590) panicked at crates/sodactl/tests/plugin_operations.rs:134:5:
assertion `left == right` failed
  left: String("none")
 right: "unknown"
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    known_read_failure_never_claims_the_referenced_operation_was_not_executed

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 11 filtered out; finished in 0.01s

error: test failed, to rerun pass `-p sodactl --test plugin_operations`
```

cross R1でNodeの再encodeによるbyte誤拒否を検知。改行と短い浮動小数点表記の現在host wireをRust実encodeとNode decoderで確認し、修正前2fileの実Node変異で指定FAILED/exact復元。新しいraw params/whole wire byte保護も各単独negativeでFAILED/exact復元（D7、cross-*.log/JSON）。

T1の初回face-version negativeはfixtureが同名更新でもdisplay IDを替えていたため、別のID判定で拒否されてgreen。実契約のstable ID/new versionへfixtureを揃え、同じversion保護を外す再negativeでFAILEDを確認した。初回green/rawとexact復元も記録し、成立数へ含めない（D2）。

T2の初回全Node試験は既存codec peer env未指定で起動assert失敗（t2-node26-initial-fixture-env-failure.log）。既存smokeのSODA_NODE_CODEC_BINを指定して全47pass、製品に回避codeを足さない。T1/T3/T4の初回compile・clippy失敗rawも各initial logに保持し、現型/APIへ修正済み。

## 起動確認（smoke）
committed独立worktree @26a4563・別Cargo targetのreleaseでRustAppCall5/NodeAppCall5/実作者例2/CLI HTTP12/literal TLS1の6入口GO。既存debugの固有138件へ重複加算しない。外部tracked clean、恒久22設定はexact bytes/SHA427c19167271f5dfbfc0ac012ab88caff2c37afb1ec0213a3faa8dc8311eb7a2へ復元、external-smoke-env.json参照。

```
smoke: 20261116-native-plugin-applications/04-sdk-cli
note: 起動確認は work 全体の性質なので、記録は親 20261116-native-plugin-applications に刻みます
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && /home/asaomaro/.cargo/bin/cargo test --release --locked --quiet -p sodashitsu-extension-sdk --test app_events

running 5 tests
.....
test result: ok. 5 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && /home/asaomaro/.local/share/fnm/node-versions/v26.13.1/installation/bin/node --test packages/extension-sdk/tests/app-events.test.mjs
✔ app call preserves typed immutable target and exact u64 without changing caller data (14.954454ms)
✔ app call rejects missing unknown alias duplicate and noncanonical identity (30.977397ms)
✔ app call enforces byte depth node key and object bounds (98.728752ms)
✔ public accessor never executes getters or proxy traps and validates current values again (1.725813ms)
✔ current host escaped strings and short float notation retain their original bounded wire sizes (23.734687ms)
ℹ tests 5
ℹ suites 0
ℹ pass 5
ℹ fail 0
ℹ cancelled 0
ℹ skipped 0
ℹ todo 0
ℹ duration_ms 333.532788
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && python3 scripts/smoke_app_sdk.py target/release/examples/app
app SDK stdio contract: actual example process; register key/version; main and UUID panel/band; shared visible/semantic increment; exact u64 echo/result; invalid input; stale action; current panes removal and clean EOF: pass
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && python3 scripts/smoke_app_sdk.py /home/asaomaro/.local/share/fnm/node-versions/v26.13.1/installation/bin/node /tmp/soda-native-live-external-omw5fkrr/worktree/packages/extension-sdk/examples/app.mjs
app SDK stdio contract: actual example process; register key/version; main and UUID panel/band; shared visible/semantic increment; exact u64 echo/result; invalid input; stale action; current panes removal and clean EOF: pass
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && /home/asaomaro/.cargo/bin/cargo test --release --locked --quiet -p sodactl --test plugin_operations

running 12 tests
............
test result: ok. 12 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 10.02s

$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && python3 scripts/smoke_app_cli_tls.py target/release/sodactl
semantic CLI TLS contract: verified owned CA and hostname, unknown/wrong CA and hostname rejected, unsafe/oversized/invalid CA rejected before send, fixed ID/outcome retained, only one request: pass
smoke: pass (exit 0, 6 本)
```

本子は新semantic CLI入口を追加したが、恒久app smokeの全結合入口は05準備後の親T6で追加する。ここではscoped smokeを実行し、恒久22設定はfinallyでexact復元する。全22の理由ない二重実行をしない。

## 未検証の穴
- 05: actual AppClient/accepted owner/main/追加ViewHost/7固定配置/selector/project/dialog/keyboard/focus/current visible owners。
- 親: 実Rust/Node SDK/native Authority/grant/API/実sodactl/servedVueの全結合、current保存/再起動・失効・遅い作者・未送信/実enqueue・本文回収・既存全browser/恒久22＋新入口。
- literal NDJSON/HTTP/TLS peerは現在SDK/CLIの契約であり、serverの権限検証を証明するfake grantではない。DTOの値を認可と呼ばない。
- 上位: artifact/task/desktop routing、残業務機能、全CLI/TUI/desktop/media/Python、他OS、正式PSS/CPU/latencyと配布。未測定を受入済みとしない。

## 正式review R1差し戻し後の検証
Rust decoderのraw70KiB上限漏れを独立reviewで検知。aidev review sent_back→test/coding承認取消→coding startを記録し、exact70KiB/+1の新回帰で修正前の失敗を確認した。guardのみを外す再負対照でも実build/指定FAILED/exact SHA復元を確認。

```
   Compiling sodashitsu-extension-sdk v0.1.0 (/workspaces/sodashiitsu-rust/crates/extension-sdk)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.62s
     Running tests/app_events.rs (target/debug/build/sodashitsu-extension-sdk/e6e07e9a987c8e56/out/app_events-e6e07e9a987c8e56)

running 1 test
test app_event_individual_wire_byte_budget_applies_before_whitespace_is_discarded ... FAILED

failures:

---- app_event_individual_wire_byte_budget_applies_before_whitespace_is_discarded stdout ----

thread 'app_event_individual_wire_byte_budget_applies_before_whitespace_is_discarded' (111368) panicked at crates/extension-sdk/tests/app_events.rs:143:5:
assertion failed: matches!(decode(&bytes),Err(e) if e.kind()==ErrorKind::ObservationLimit)
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    app_event_individual_wire_byte_budget_applies_before_whitespace_is_discarded

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 5 filtered out; finished in 0.00s

error: test failed, to rerun pass `-p sodashitsu-extension-sdk --test app_events`
```

修正後Rust36と実作者stdio/clippy/fmt pass。Node48/CLI52と他のstdio/TLSはproduct不変更なので前回結果を再利用し、全体を再実行しない。committed修正の外部Rust decoder/実例再smokeは後述。

修正committed @7b852da・独立targetのRust decoder6/実Rust app例1は再smoke2入口GO。外部tracked clean、恒久22設定は同じSHAへexact復元。変更のないNode/CLIの再実行はしていない。

```
smoke: 20261116-native-plugin-applications/04-sdk-cli
note: 起動確認は work 全体の性質なので、記録は親 20261116-native-plugin-applications に刻みます
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && /home/asaomaro/.cargo/bin/cargo test --release --locked --quiet -p sodashitsu-extension-sdk --test app_events

running 6 tests
......
test result: ok. 6 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && python3 scripts/smoke_app_sdk.py target/release/examples/app
app SDK stdio contract: actual example process; register key/version; main and UUID panel/band; shared visible/semantic increment; exact u64 echo/result; invalid input; stale action; current panes removal and clean EOF: pass
smoke: pass (exit 0, 2 本)
```

## 親統合D4からの差し戻し後
親のnative producer順とCLI効果分類の不整合を、現consumerの全9 non-success status期待へ反映した修正前の実出力。親test sent_back→04review/test/coding取消→coding startを記録。

```
   Compiling sodactl v0.1.0 (/workspaces/sodashiitsu-rust/crates/sodactl)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 1.44s
     Running tests/plugin_operations.rs (target/debug/build/sodactl/dbfbdfe6868048d7/out/plugin_operations-dbfbdfe6868048d7)

running 1 test
test post_attempt_http_failure_keeps_id_unknown_effect_and_never_echoes_author_or_headers ... FAILED

failures:

---- post_attempt_http_failure_keeps_id_unknown_effect_and_never_echoes_author_or_headers stdout ----

thread 'post_attempt_http_failure_keeps_id_unknown_effect_and_never_echoes_author_or_headers' (478369) panicked at crates/sodactl/tests/plugin_operations.rs:134:5:
assertion `left == right` failed
  left: String("none")
 right: "unknown"
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    post_attempt_http_failure_keeps_id_unknown_effect_and_never_echoes_author_or_headers

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 11 filtered out; finished in 0.11s

error: test failed, to rerun pass `-p sodactl --test plugin_operations`
```

callの試行後HTTP失敗は4xxもunknownへ。実recordのeffectとpresend入力/CA失敗を混同せず、known readと同じIDを保持する。CLI全52pass（parent-repair-cli-positive.log）、他のRust SDK36/Node48/stdio2/TLS1はproduct不変更で前回結果を再利用し、合計139uniqueのまま。HTTP unknown保護1つを外す実Rust rebuildで同じ指定FAILED/exact SHA復元→対象再pass（parent-negative-*.log/JSON）。negative合計22。T4/cross上限をリセットせず正式修正再review R3で受け入れる。

親D4修正committed @5968112の独立target releaseでCLI HTTP12/実TLS1の2入口を再smokeしてGO。全CLI52・clippy -Dwarnings・fmt pass。恒久23設定はexact bytes/SHA739fb1a2bdf0997c29eca821604ac09f43b9c4e29bd8d33f3a68357bb4e730cfへ復元、外部tracked clean。元の139uniqueと22negativeとして確認し、再実行を加算しない。

```
smoke: 20261116-native-plugin-applications/04-sdk-cli
note: 起動確認は work 全体の性質なので、記録は親 20261116-native-plugin-applications に刻みます
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && /home/asaomaro/.cargo/bin/cargo test --release --locked --quiet -p sodactl --test plugin_operations

running 12 tests
............
test result: ok. 12 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 10.01s

$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && python3 scripts/smoke_app_cli_tls.py target/release/sodactl
semantic CLI TLS contract: verified owned CA and hostname, unknown/wrong CA and hostname rejected, unsafe/oversized/invalid CA rejected before send, fixed ID/outcome retained, only one request: pass
smoke: pass (exit 0, 2 本)
```

## 親全smokeの配布consumer fixture修正
SDK indexからapp.mjsが必要になった現在依存を、既存packaged SDK fixtureへ1ファイル追加。製品SDK/許可/hostには変更を入れない。親rawと正式sent_backを経た修正前出力。

```
running 2 tests
actual_packaged_rust_and_node_user_code_requires_enable_and_rechecks_restart_and_startup --- FAILED
actual_packaged_project_code_obeys_current_screen_approval_update_and_revocation --- FAILED

failures:

---- actual_packaged_rust_and_node_user_code_requires_enable_and_rechecks_restart_and_startup stdout ----

thread 'actual_packaged_rust_and_node_user_code_requires_enable_and_rechecks_restart_and_startup' (531783) panicked at crates/server/tests/extension_packages.rs:163:6:
called `Result::unwrap()` on an `Err` value: Elapsed(())
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace

---- actual_packaged_project_code_obeys_current_screen_approval_update_and_revocation stdout ----

thread 'actual_packaged_project_code_obeys_current_screen_approval_update_and_revocation' (531782) panicked at crates/server/tests/extension_packages.rs:163:6:
called `Result::unwrap()` on an `Err` value: Elapsed(())


failures:
    actual_packaged_project_code_obeys_current_screen_approval_update_and_revocation
    actual_packaged_rust_and_node_user_code_requires_enable_and_rechecks_restart_and_startup

test result: FAILED. 0 passed; 2 failed; 0 ignored; 0 measured; 0 filtered out; finished in 12.18s

error: test failed, to rerun pass `-p sodashitsu-server --test extension_packages`
smoke: fail (exit 101, 23 本)
```

修正後の実user/project packaged Rust/Node2ケースpass（package-fixture-repair-positive.log）。以前の139＋追加確認2=141unique、negative22（このtest-only fixture修正に不要な実装mirror negativeは追加しない）。同じ2ケースのexternal再実行を重複加算しない。前15入口は製品不変更でGOを再利用する。

修正committed @c6197d9の外部別targetでactual packaged SDK2ケースの起動確認GO。恒久23configのexact SHA復元・external tracked cleanを確認（package-external-env.json）。同じ2件は再加算しない。

```
smoke: 20261116-native-plugin-applications/04-sdk-cli
note: 起動確認は work 全体の性質なので、記録は親 20261116-native-plugin-applications に刻みます
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && /home/asaomaro/.cargo/bin/cargo test --release --locked --quiet -p sodashitsu-server --features test-support --test extension_packages

running 2 tests
..
test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 8.60s

smoke: pass (exit 0)
```
