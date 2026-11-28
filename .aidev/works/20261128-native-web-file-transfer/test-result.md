# 検証記録

## T1: 型と共有保存

- `/home/asaomaro/.cargo/bin/cargo test --release --locked -p sodashitsu-protocol --features json dropped_file`: exit 0、4 passed / 0 failed。
- `/home/asaomaro/.cargo/bin/cargo test --release --locked -p sodashitsu-server --lib dropped_file`: exit 0、13 passed / 0 failed。Stop、StreamInput、実storage、HTTP、未収束時の結果と排他を含む。全server試験の実行ではない。
- `/home/asaomaro/.cargo/bin/cargo fmt -- --check`: exit 0。`git diff --check` も成功。
- 生ログ: `.git/aidev-notification-fixtures/t1-protocol.log`、`t1-server-fixed.log`、`t1-fmt.log`。T2から使うAPIの未使用警告はこの段階に残る。
- Rootは固定TSの転送順・成功prefix・一括引用と、既存Rustのstorage／Operation／所有境界を直読。T1の独立点検は第1回must 1件、第2回0件。Remote actorの実admitはT2の実bridge試験まで未検証。

### 回帰の負対照

既存HTTPの切断後の応答優先退行は旧候補で9 passed / 1 failed、修正後は現行の認可失効優先へ復帰。生ログは `t1-server.log`。

未収束の修正だけを反転してreleaseを再buildし、実保存のAfterPublish gateと短いworker/cleanup期限で次の失敗を確認した。gate解放とslot回収後に失敗させている。反転時と原本、復元後と固定候補のcmpはいずれもexit 0。生ログ `t1-unsettled-negative.log`:

```text
running 1 test
test runtime::http::dropped_file::tests::dropped_file_unsettled_worker_returns_unknown_but_keeps_slot ... FAILED

failures:

---- runtime::http::dropped_file::tests::dropped_file_unsettled_worker_returns_unknown_but_keeps_slot stdout ----

thread 'runtime::http::dropped_file::tests::dropped_file_unsettled_worker_returns_unknown_but_keeps_slot' (888158) panicked at crates/server/src/runtime/http/dropped_file/tests.rs:427:10:
result must not wait indefinitely for settlement: Elapsed(())
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    runtime::http::dropped_file::tests::dropped_file_unsettled_worker_returns_unknown_but_keeps_slot

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 1379 filtered out; finished in 2.04s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

修正後は同じ回帰が成功。期限内Unknown応答、worker保留中の次の受付429、worker解放後の次の受付201を実HTTPとstorageで確認した。保存枠の監督は呼出結果の寿命から独立する。

## T2: SSHの型付き転送と中継

- `/home/asaomaro/.cargo/bin/cargo test --release --locked -p sodashitsu-server --lib dropped_file`: exit 0、22 passed / 0 failed。T1の関連試験を含む最終候補の件数であり、T1の13件と足し上げない。実bridge actorの空ファイル・複数chunk保存、4件の順次ACK、begin ACK前の取消、別IDと不正offset、worker保留中のping・取消、物理path応答時の失効、Completion通知の喪失を含む。
- `cargo test --release --locked -p sodashitsu-machines --lib`: exit 0、0件。これをHello/parserの検証とは数えず、`--test wire` を追加し exit 0、10 passed / 0 failed。
- `cargo fmt -- --check` と `git diff --check`: exit 0。
- 生ログ: `.git/aidev-notification-fixtures/file-t2-r2-server.log`、`file-t2-machines.log`、`file-t2-machines-wire.log`、`file-t2-fmt.log`。正式な独立点検は第1回must 1件、第2回0件。rootは共有Completion、A/Bの入力境界、対応機能の広告、実送信の認可と中断の所有を原文で確認した。
- T1時点で未検証だったRemote actor経由のadmitを、実bridge fixtureで確認した。配布Vue・実OpenSSHを含む経路の受入はT4まで未検証。
- 中間の型確認2エラーは修正済み。編集中の全ターゲット試験は不要なLTOが含まれたため中断。中間候補21件の成功は、最終固定候補の22件と別の実行として保持し、合格総数へ重複計上しない。

### Completion喪失の負対照

永久pendingへの旧変換だけを戻してreleaseを再buildした。実Completion watchのsender喪失を使うScreen試験は次のとおり失敗し、固定版を復元してcmp一致後の同じ試験は成功した。生ログ `file-t2-negative.log`:

```text
running 1 test
test runtime::ws::dropped_file::tests::dropped_file_completion_sender_loss_wakes_screen_with_error ... FAILED

failures:

---- runtime::ws::dropped_file::tests::dropped_file_completion_sender_loss_wakes_screen_with_error stdout ----

thread 'runtime::ws::dropped_file::tests::dropped_file_completion_sender_loss_wakes_screen_with_error' (946758) panicked at crates/server/src/runtime/ws/dropped_file.rs:452:14:
sender loss must wake the screen: Elapsed(())
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    runtime::ws::dropped_file::tests::dropped_file_completion_sender_loss_wakes_screen_with_error

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 1388 filtered out; finished in 0.10s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```
