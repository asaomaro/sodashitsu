# テスト結果: app contract producer

## 実行したもの
- pure apps: T1/T2 `cargo test -p sodashitsu-apps` — unit20 + compilefail4 = 24 passed / 0 failed / 0 skipped。t2-positive.log。
- host: T6 `cargo test -p sodashitsu-extension-host --features controller --lib --test admitted_declarations --test app_owned_transport --test controller_runtime --test flow_outbox` — lib56 + admitted3 + real peer1 + runtime20 + flow9 = 89 passed / 0 failed / 0 skipped。t6-positive.log。
- 子の固有件数は113。外部release実行は同じテストの再確認なので加算しない。
- workspace all-target consumer check / scoped source clippy -Dwarnings / `cargo fmt -- --check`: t6-consumers.log / t6-clippy.log / t6-fmt.log に成功出力。
- 23 single-policy negatives: T1=6/T2=5/T3=3/T4=6/T6=3。各 t*-negative-*.log の指定 FAILED と t*-negative-restoration.json のexact bytes/SHA復元。全mutation終了後のpositive再確認に成功。

## 受け入れ基準ごとの判定
- AC1/AC2: 子のproducer範囲pass。実admit後のkey/digest/main/viewを固定し、未承認/無効宣言を混合しない。現在domain/Doc/binding/再起動は02と親へ。
- AC4: 子のproducer範囲pass。strict register/result、immutable call/target、実weak link→別processへの64KiB超/u64配送を確認。SDK/実操作APIは03/04と親へ。
- AC5: 子のproducer範囲pass。Full再検査/実send一回/未送信失効・容量破棄の固定ID通知。実App Model/deadline/journal/Docとの結合は03と親へ。
- AC6: 値・encoded予算・queue所有・redacted debugのproducer範囲pass。OS heap/CPU保証ではない。
- AC7: 重要taskcheck5件0、cross R1 must1をT6で修正しcross R2=0、committed外部release smoke成功。fresh finalはreview工程で実施。

## 失敗の証跡
正式testラウンドでは失敗していない。coding初回compile修正はt4-initial-compile.log、cross指摘の変更前回帰はt6-before-fix-eviction.logとt6-before-fix-rejection.logに実コマンド出力を保存済み。負対照の意図したFAILEDも各raw logに保持する。正式testの失敗を隠していない。

## 起動確認（smoke）
子は利用者向け入口を追加しないcontract library/host接点なので、恒久22コマンドは据え置き、03/04/05および親で新app入口を追加する。独立committed worktree @5396550/別targetでscoped pure・host・実admitted process/weak-link peerをrelease実行。root設定はfinallyでexact bytes/SHA復元、外部tracked clean。external-smoke-env.json参照。

```
smoke: 20261116-native-plugin-applications/01-contract
note: 起動確認は work 全体の性質なので、記録は親 20261116-native-plugin-applications に刻みます
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && /home/asaomaro/.cargo/bin/cargo test --release --locked --quiet -p sodashitsu-apps

running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s


running 8 tests
........
test result: ok. 8 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s


running 12 tests
............
test result: ok. 12 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s


running 4 tests
....
test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.03s

$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && /home/asaomaro/.cargo/bin/cargo test --release --locked --quiet -p sodashitsu-extension-host --features controller --lib --test app_owned_transport --test admitted_declarations --test flow_outbox

running 56 tests
........................................................
test result: ok. 56 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 4.06s


running 3 tests
...
test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 4.02s


running 1 test
.
test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 2.03s


running 9 tests
.........
test result: ok. 9 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s

smoke: pass (exit 0, 2 本)
```

## 未検証の穴（skip / 環境不足）
- 02: current PaneContent/project_dir/views/domain保存、実Hub terminal所有とSource revision。
- 03: App Broker/current Doc/operation journal/同session grant/API/30秒期限/作者返答の実意味。
- 04: actual Rust/Node SDK登録/操作・current認証CLI。
- 05/親: 実served VueとAPI/SDKの全結合、無PTY/通常再起動と新恒久smoke。trusted provider/NDJSON peerをこの受入の代わりにしない。
- OS実機/正式PSS・CPU/latency・desktop等は上位移行の残task。未測定を受入としない。
