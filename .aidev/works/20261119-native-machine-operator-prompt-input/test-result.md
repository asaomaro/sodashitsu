# 検証 — 操作元Aの追加指示

- T1の専用コーデック11件とサーバーの対象14件が通過した。同じActor、runと指示ID、引渡し済み状態、同じ物理PJの確認を検証した。未引渡し、別の引受、照合待ち中のプロジェクト置換と元の名前に戻した後の再取得は拒否した。

- T2のサーバー対象5件が通過した。制御文字を含む64KiBの本文は0600のファイルに保存し、端末用の案内は生成名だけから作る。重複で上書きせず、リンクや作業先の再作成を拒否する。公開後に待つ側を取り消しても私用ファイルを回収した。

回収する所有者のDropだけを無効化すると、待機側を取り消した後の同じ検証でファイルが残り、期限切れとなった。

```text
running 1 test
test runtime::operator_requests::machine::tests::followup_file_cleanup_outlives_a_waiter_dropped_after_publication ... FAILED

failures:

---- runtime::operator_requests::machine::tests::followup_file_cleanup_outlives_a_waiter_dropped_after_publication stdout ----

thread 'runtime::operator_requests::machine::tests::followup_file_cleanup_outlives_a_waiter_dropped_after_publication' (1355959) panicked at crates/server/src/runtime/operator_requests/machine/tests.rs:245:6:
called `Result::unwrap()` on an `Err` value: Elapsed(())
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    runtime::operator_requests::machine::tests::followup_file_cleanup_outlives_a_waiter_dropped_after_publication

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 782 filtered out; finished in 3.03s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

- T3で実PTY、ローカルソケットと実ブリッジのPinを使った対象試験が通過した。同じ通常権限から、現行の待機を一度消費して固定の入力を全バイト書けた。通常入力後の古い待機、消費済みの世代、会話の更新、物理接続の停止を拒否した。
