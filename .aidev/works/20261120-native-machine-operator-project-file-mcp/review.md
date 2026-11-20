# 点検 — 担当MCPの固定プロジェクト読み取り

## タスク点検ログ

- T1の点検で、0バイトのフォールバックを認可失効かつ通信期限内に限定した。通常のタイムアウトとI/Oの失敗を `stale_pane` に分類しない。独立再点検は指摘0件。実ペインで通常応答・B由来の拒否・1バイト送信後のEOFの3件が通過した。

- T2はCLIと同じ入力型・固定ペイン・応答照合へ結線した。不正入力、既定値、検索の上限付近の有効な応答と部分結果を含むRust8件が通過し、独立点検は指摘0件。

### T1の負の対照

ペインの書き込みをrunだけの同期に戻し、部分送信でも拒否行を追加するコードで対象を再ビルドした。正のデータとB由来の拒否が漏れ、部分送信の末尾に拒否が足されて3件とも失敗した。復元したソースが元ファイルと一致することを `cmp` で確認した。

```text
running 3 tests

thread 'runtime::machines::scope::tests::machine_launch::operator_file_publication::file_publication_closes_an_incomplete_line_after_held_login_revocation' (1805350) panicked at crates/server/src/runtime/machines/scope/tests/machine_launch/operator_file_publication.rs:89:9:
assertion `left == right` failed
  left: [123, 123, 34, 101, 114, 114, 111, 114, 34, 58, 123, 34, 99, 111, 100, 101, 34, 58, 34, 115, 116, 97, 108, 101, 95, 112, 97, 110, 101, 34, 125, 44, 34, 118, 101, 114, 115, 105, 111, 110, 34, 58, 49, 125, 10]
 right: [123]
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
test runtime::machines::scope::tests::machine_launch::operator_file_publication::file_publication_closes_an_incomplete_line_after_held_login_revocation ... FAILED

thread 'runtime::machines::scope::tests::machine_launch::operator_file_publication::file_publication_suppresses_b_refusal_after_held_login_revocation' (1805351) panicked at crates/server/src/runtime/machines/scope/tests/machine_launch/operator_file_publication.rs:92:9:
assertion `left == right` failed
  left: Some(Rejected(InvalidRequest))
 right: Some(Rejected(StalePane))
test runtime::machines::scope::tests::machine_launch::operator_file_publication::file_publication_suppresses_b_refusal_after_held_login_revocation ... FAILED

thread 'runtime::machines::scope::tests::machine_launch::operator_file_publication::file_publication_suppresses_complete_body_after_held_login_revocation' (1805352) panicked at crates/server/src/runtime/machines/scope/tests/machine_launch/operator_file_publication.rs:92:9:
assertion `left == right` failed
  left: None
 right: Some(Rejected(StalePane))
test runtime::machines::scope::tests::machine_launch::operator_file_publication::file_publication_suppresses_complete_body_after_held_login_revocation ... FAILED

failures:

failures:
    runtime::machines::scope::tests::machine_launch::operator_file_publication::file_publication_closes_an_incomplete_line_after_held_login_revocation
    runtime::machines::scope::tests::machine_launch::operator_file_publication::file_publication_suppresses_b_refusal_after_held_login_revocation
    runtime::machines::scope::tests::machine_launch::operator_file_publication::file_publication_suppresses_complete_body_after_held_login_revocation

test result: FAILED. 0 passed; 3 failed; 0 ignored; 0 measured; 838 filtered out; finished in 0.18s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```
