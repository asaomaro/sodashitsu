# 検証 — 追跡付きPTY入力

- T1の `cargo test --offline --locked -p sodashitsu-pty --features process` でユニット32件・実PTY6件が通過した。パケットの破棄で残量を回収し、書込み済み3バイトまたは未開始を一度返す。
- `--no-default-features` は5件が通過した。実行機能なしの型を確認した。
- T2の実PTY2件が通過した。期限切れは未書込み、rawの4バイトは受領と読戻しが一致した。64KiBの先行パケットの一部が書けた時点で期限を切り、後続の期限切れと共有キューの満杯、最終的な枠の回収、子の停止を確認した。

## 配布用の隔離検証

製品 `0c54ff5` で実行機能付き40件、実行機能なし5件、既存の実Linux PTY配布スモーク1件が通過した。実TTYのforeground group、rawバイト、WINCHとpixel resize、終了とFDの回収を確認した。隔離worktreeの追跡対象は変更されず、smoke設定52入口は復元した。

非Linux用の代替入口は実行機能を無効にしたビルドで検証した。他OSの実機検証は親計画に残る。[配布検証ログ](external-pty-input-receipt.log) [集計](external-pty-input-receipt.json)

## 結果の通知を受け取らない場合

実PTYで4バイトの全量確認の後、受領値を捨てた追跡付き入力と後続の通常入力も、元の順で一度ずつ読み戻した。受領値が閉じた場合に入力をスキップする変更だけを一時的に加えた負対照では、実PTYの読み戻しが期限切れとなった。製品コードの復元を確認した。

```text
running 1 test
test linux::tests::tracked_real_input_reports_all_bytes_and_discards_expired_bytes ... FAILED

failures:

---- linux::tests::tracked_real_input_reports_all_bytes_and_discards_expired_bytes stdout ----

thread 'linux::tests::tracked_real_input_reports_all_bytes_and_discards_expired_bytes' (1253717) panicked at crates/pty/src/linux/mod.rs:436:18:
called `Result::unwrap()` on an `Err` value: Elapsed(())
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    linux::tests::tracked_real_input_reports_all_bytes_and_discards_expired_bytes

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 33 filtered out; finished in 4.02s

error: test failed, to rerun pass `-p sodashitsu-pty --lib`
```

製品 `0ebd1cf` のR2で、受取側の破棄と後続の通常入力を含む同じRust45件と実Linux PTYスモーク1件が通過した。隔離worktreeは変更されず、smoke設定52入口は復元した。[R2ログ](external-pty-input-receipt-r2.log) [集計](external-pty-input-receipt-r2.json)
