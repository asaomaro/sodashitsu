# 試験結果 · 実行中のペインから分割して起動した子の連携線

## 実PTYの待機経路

最初に、親子の保存中でも端末の入力とACKが進むことを調べた。内部へ直接保存を置いた候補は通常操作を別の待ちへ流す予約を取っていなかった。修正前の出力。

```text
thread 'runtime::ws::graph::tests::lineage_tests::auto_lineage_first_report_publishes_one_revision_without_stopping_live_input' (1382936) panicked at crates/server/src/runtime/ws/graph/tests/arrangement_tests.rs:57:6:
ordinary PTY input and its display must complete while arrangement is held: Elapsed(())
test result: FAILED. 1 passed; 1 failed; 0 ignored; 0 measured; 1323 filtered out; finished in 2.66s
```

既存の発行予約で先に通常入力の経路を切替え、連携線の3件と既存のGit worktreeの8件を実PTYと物理WSで確認した。
