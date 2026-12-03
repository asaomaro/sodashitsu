# テスト結果: 端末別リマインダー

現在はcoding T1の検証記録。GTK・音声のT2/T3と正式なtest工程は未完了で、work全体の受け入れ・進捗率にはまだ計上しない。

## 実行したもの

- 共有protocol: `cargo test --release --locked -p sodashitsu-protocol --features json desktop_reminders` — 1 passed。[生出力](evidence/t1-protocol-v1.log)
- server: `cargo test --release --locked -p sodashitsu-server --features test-support --lib reminders` — 8 passed、0 failed、0 ignored。[生出力](evidence/t1-server-v3.log)
- 同じ確定したserver test binaryの `schedules --test-threads=2` — 23 passed。一般予約の認証・保存・実PTY・停止・bridgeなどを再ビルドせず検証した。[生出力](evidence/t1-legacy-schedules-v3.log)
- `cargo fmt -- --check`・Python AST・通常の `cargo build --release --locked -p sodashitsu-server --bin soda` — exit 0。[整形](evidence/t1-fmt-v3.log) [構文](evidence/t1-python-v3.log) [配布用build](evidence/t1-build-normal-v3.log)
- 通常release binaryの隔離実API smoke — 認証、別端末の対象一致、期限前削除、到着後の予約削除と確認、停止中の期日・再起動、一般コマンド予約の共存、壊れた専用保存の局所障害が通った。独立したstateで、エスケープの多い本文がバイト枠に達した際の413、既存内容の保持、再起動後の読戻しも通った。[生出力](evidence/t1-live-runtime-v3.log)

Rustの一意な検証ケースは計32（1+8+23）。補助診断で実行した状態処理5件は同じ同期テストを取り出したものなので重複計上しない。NCの再実行も新しいケース数に加えない。

## 受け入れ基準ごとの判定

- AC1〜AC6: T1サーバー部を検証済み。GTKからの利用を含むwork全体の判定はT2/T3で行う。
- AC7・AC-I1〜AC-I5: GTK・音声の実装と実操作が未完了。

## 失敗の証跡

初回serverは2 passed / 3 failed。[原出力](evidence/t1-server-v1.log)

```text
$ /home/asaomaro/.cargo/bin/cargo test --release --locked -p sodashitsu-server --features test-support --lib reminders
failures:

---- runtime::reminders::tests::due_delete_ack_and_recovery_keep_one_durable_arrival stdout ----

thread 'runtime::reminders::tests::due_delete_ack_and_recovery_keep_one_durable_arrival' (1585556) panicked at crates/server/src/runtime/reminders.rs:448:81:
called `Result::unwrap()` on an `Err` value: InvalidState
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace

---- runtime::http::reminders::tests::save_failure_is_local_and_unknown_is_distinguished_from_rejection stdout ----

thread 'runtime::http::reminders::tests::save_failure_is_local_and_unknown_is_distinguished_from_rejection' (1585553) panicked at crates/server/src/runtime/http/reminders.rs:341:10:
called `Result::unwrap()` on an `Err` value: Elapsed(())

---- runtime::reminders::tests::accepted_save_survives_caller_drop_and_queued_revoked_caller_is_rejected stdout ----

thread 'runtime::reminders::tests::accepted_save_survives_caller_drop_and_queued_revoked_caller_is_rejected' (1585554) panicked at crates/server/src/runtime/reminders.rs:527:14:
called `Result::unwrap()` on an `Err` value: reqwest::Error { kind: Request, url: "http://127.0.0.1:44523/api/v1/logout", source: TimedOut }


failures:
    runtime::http::reminders::tests::save_failure_is_local_and_unknown_is_distinguished_from_rejection
    runtime::reminders::tests::accepted_save_survives_caller_drop_and_queued_revoked_caller_is_rejected
    runtime::reminders::tests::due_delete_ack_and_recovery_keep_one_durable_arrival

test result: FAILED. 2 passed; 3 failed; 0 ignored; 0 measured; 1481 filtered out; finished in 6.05s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

次のserverも3 passed / 3 failedで、推定したdeserialize修正では直らなかった。

```text
$ /home/asaomaro/.cargo/bin/cargo test --release --locked -p sodashitsu-server --features test-support --lib reminders
failures:

---- runtime::reminders::tests::due_delete_ack_and_recovery_keep_one_durable_arrival stdout ----

thread 'runtime::reminders::tests::due_delete_ack_and_recovery_keep_one_durable_arrival' (1592737) panicked at crates/server/src/runtime/reminders.rs:506:81:
called `Result::unwrap()` on an `Err` value: InvalidState
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace

---- runtime::reminders::tests::same_deadline_delivers_all_due_in_one_revision_and_order stdout ----

thread 'runtime::reminders::tests::same_deadline_delivers_all_due_in_one_revision_and_order' (1592738) panicked at crates/server/src/runtime/reminders.rs:583:82:
called `Result::unwrap()` on an `Err` value: InvalidState

---- runtime::http::reminders::tests::save_failure_is_local_and_unknown_is_distinguished_from_rejection stdout ----

thread 'runtime::http::reminders::tests::save_failure_is_local_and_unknown_is_distinguished_from_rejection' (1592734) panicked at crates/server/src/runtime/http/reminders.rs:341:10:
called `Result::unwrap()` on an `Err` value: Elapsed(())


failures:
    runtime::http::reminders::tests::save_failure_is_local_and_unknown_is_distinguished_from_rejection
    runtime::reminders::tests::due_delete_ack_and_recovery_keep_one_durable_arrival
    runtime::reminders::tests::same_deadline_delivers_all_due_in_one_revision_and_order

test result: FAILED. 3 passed; 3 failed; 0 ignored; 0 measured; 1481 filtered out; finished in 4.09s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

[原出力](evidence/t1-server-v2.log)。共有JSONパーサーの8MiB上限に対して16MiBを渡す設定不一致をfresh debugとroot直読で特定した。同依存の小さなrelease probeは16MiBでInvalidLimits、8MiBで成功し、原型flattenのroundtripも通った。不要なdeserialize追加を撤去し、8MiBと全pendingの将来到着分のバイト枠予約に修正した。[probe](evidence/parse-probe-cargo-v1.log)。保存ロックを保持したまま同じロックが必要なlogoutの完了を待つ試験は、実ResetToken受付による同期失効→保存解放→reset完了待ちの順へ修正した。

## 回帰の負対照

- 保存復元: 固定した修正前test binaryの既存recovery caseはInvalidStateで失敗し、同じ修正済みbinaryの同一caseは通った。テスト本文とhelpersのbytesは修正前後で一致している。[負例](evidence/t1-parse-control-negative-v3.log) [正例](evidence/t1-parse-control-positive-v3.log)
- 同一期日: 固定した修正前の通常配布用binaryでは、期日から2,209ms後に6件中3件となり、期待する6件のassertionが失敗した。同じ試験コードの修正済みbinaryは6件を確認できた。正例→負例→同じ正例への復帰を実行した。[初回正例](evidence/t1-batch-control-initial-positive-v3.log) [負例](evidence/t1-batch-control-negative-v3.log) [復帰正例](evidence/t1-batch-control-positive-v3.log) [試験コード](evidence/batch-control-source.txt)
- source1760件の最終freeze、成果物・試験コードのhashとmodeを照合し、作業ソースには変異を当てていない。[整合確認](evidence/t1-control-integrity-v3.json) [test binary](evidence/server-tests-receipt.json) [通常binary](evidence/soda-receipt.json)。実APIは同じ試験コード・相対期日・観測幅で、隔離したUUID・ログイン・現在時刻をrunごとに生成している。
- 修正前の成果物は同じ現在形式のT1実装であり、旧Node版や環境準備の失敗を対照に使っていない。保存復元のcaseでは同じ入力生成とSerdeの保存形式、同一期日では空の隔離stateと6件の小さい本文を使用するため、後者で16MiBの既存保存読戻し問題やバイト枠へは到達しない。

## 起動確認（smoke）

T1の通常binaryから実サーバーを起動した結果:

```text
ok isolated authenticated reminders, restart, device separation, schedules and corrupt state
ok escaped reminder byte budget, rejection and restart
```

committed外部worktreeで行う正式な `aidev smoke` は、T3を含むwork全体の実装後に実施する。

## 未検証の穴（skip / 環境不足）

- 保存後の結果不明は、実置換後の結果をtest hookで失う制御試験。物理ファイルシステムに不明な結果を起こしたという証拠にはしない。
- 容量内の全受理予約の到着と保存復元はRustの実モデルで検証した。実APIの大量エスケープ試験は、413・不変・再起動までを観測した。
- T1のtaskcheck R1/R2は各0件。上限後に確定した設定修正とバイト枠の規則は、rootの実行検証に加えて後続cross・独立最終レビューの対象とする。追加のtaskcheckラウンドは設けない。
- 本workの完了対象はLinux。GTK・音声・正式smoke・cross・最終レビューは引き続き未完了。
