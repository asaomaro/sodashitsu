# 点検 — 担当MCPの固定Git読み取り

## タスク点検ログ

### T1のタスク点検

独立点検は指摘0件。正常Git結果、実Gitの非UTF-8名でBから返った拒否、最初の1バイトを書いた後での失効を個別に観測した。旧来の認可のまま公開し部分送信にも失効行を追加する負の対照では、3件とも失敗した。ソースの復元後に退避版との一致を cmp で確認した。復元後はGitとファイルの公開を含む関連Rust23件が通過した。

```text
running 3 tests

thread 'runtime::machines::scope::tests::machine_launch::operator_git_publication::git_publication_suppresses_data_after_held_login_revocation' (2095864) panicked at crates/server/src/runtime/machines/scope/tests/machine_launch/operator_git_publication.rs:91:9:
assertion `left == right` failed
  left: None
 right: Some(Rejected(StalePane))
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
test runtime::machines::scope::tests::machine_launch::operator_git_publication::git_publication_suppresses_data_after_held_login_revocation ... FAILED

thread 'runtime::machines::scope::tests::machine_launch::operator_git_publication::git_publication_does_not_append_to_a_partial_reply_after_held_login_revocation' (2095862) panicked at crates/server/src/runtime/machines/scope/tests/machine_launch/operator_git_publication.rs:88:9:
assertion `left == right` failed
  left: [123, 123, 34, 101, 114, 114, 111, 114, 34, 58, 123, 34, 99, 111, 100, 101, 34, 58, 34, 115, 116, 97, 108, 101, 95, 112, 97, 110, 101, 34, 125, 44, 34, 118, 101, 114, 115, 105, 111, 110, 34, 58, 49, 125, 10]
 right: [123]
test runtime::machines::scope::tests::machine_launch::operator_git_publication::git_publication_does_not_append_to_a_partial_reply_after_held_login_revocation ... FAILED

thread 'runtime::machines::scope::tests::machine_launch::operator_git_publication::git_publication_suppresses_b_refusal_after_held_login_revocation' (2095863) panicked at crates/server/src/runtime/machines/scope/tests/machine_launch/operator_git_publication.rs:91:9:
assertion `left == right` failed
  left: Some(Rejected(Unavailable))
 right: Some(Rejected(StalePane))
test runtime::machines::scope::tests::machine_launch::operator_git_publication::git_publication_suppresses_b_refusal_after_held_login_revocation ... FAILED

failures:

failures:
    runtime::machines::scope::tests::machine_launch::operator_git_publication::git_publication_does_not_append_to_a_partial_reply_after_held_login_revocation
    runtime::machines::scope::tests::machine_launch::operator_git_publication::git_publication_suppresses_b_refusal_after_held_login_revocation
    runtime::machines::scope::tests::machine_launch::operator_git_publication::git_publication_suppresses_data_after_held_login_revocation

test result: FAILED. 0 passed; 3 failed; 0 ignored; 0 measured; 843 filtered out; finished in 0.21s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```
