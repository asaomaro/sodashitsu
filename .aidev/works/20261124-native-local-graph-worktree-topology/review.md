# Git worktree構成の点検

## T2の第1回点検

- [must] Gitの終了128は管理外と構文不正でも同じ。実Gitの結果を区別し、設定不正で既存の確認値を消さない。 [conv:-]
- [should] bare本体と通常本体の.git内を、作業ツリーの所属に採用しない。Gitの作業ツリー内判定を用いる。 [conv:-]
- [should] Linuxでパス末尾のCRはパスの一部。診断の整形で実際のキーを変えない。 [conv:-]

## 修正前の実Git試験

```text
   Compiling sodashitsu-server v0.1.0 (/workspaces/sodashiitsu-rust/crates/server)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 1m 27s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-server/04eaa75429d75b4f/out/sodashitsu_server-04eaa75429d75b4f)

running 5 tests
test runtime::git_history::tests::graph_worktree_identity_keeps_malformed_output_and_unlaunched_git_unknown ... ok
test runtime::git_history::tests::graph_worktree_identity_distinguishes_corrupt_configuration_from_nonmembership ... FAILED
test runtime::git_history::tests::graph_worktree_identity_preserves_a_literal_carriage_return_in_the_metadata_name ... FAILED
test runtime::git_history::tests::graph_worktree_identity_ignores_bare_and_metadata_only_directories ... FAILED
test runtime::git_history::tests::graph_worktree_identity_matches_real_git_across_roots_and_separate_metadata ... ok

failures:

---- runtime::git_history::tests::graph_worktree_identity_distinguishes_corrupt_configuration_from_nonmembership stdout ----

thread 'runtime::git_history::tests::graph_worktree_identity_distinguishes_corrupt_configuration_from_nonmembership' (1112105) panicked at crates/server/src/runtime/git_history/tests.rs:509:5:
assertion `left == right` failed
  left: (Ok(None), Ok(None))
 right: (Err(Failed), Ok(None))
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace

---- runtime::git_history::tests::graph_worktree_identity_preserves_a_literal_carriage_return_in_the_metadata_name stdout ----

thread 'runtime::git_history::tests::graph_worktree_identity_preserves_a_literal_carriage_return_in_the_metadata_name' (1112109) panicked at crates/server/src/runtime/git_history/tests.rs:572:5:
assertion `left == right` failed
  left: "/tmp/soda-git-history-22345b29-7065-4169-a05d-bd9193f3fce9/metadata"
 right: "/tmp/soda-git-history-22345b29-7065-4169-a05d-bd9193f3fce9/metadata\r"

---- runtime::git_history::tests::graph_worktree_identity_ignores_bare_and_metadata_only_directories stdout ----

thread 'runtime::git_history::tests::graph_worktree_identity_ignores_bare_and_metadata_only_directories' (1112106) panicked at crates/server/src/runtime/git_history/tests.rs:542:5:
assertion `left == right` failed
  left: [Some(WorktreeIdentity { common: "/tmp/soda-git-history-69c035a2-de47-4072-b855-11a6860fb7d7/bare", worktree: "/tmp/soda-git-history-69c035a2-de47-4072-b855-11a6860fb7d7/bare" }), Some(WorktreeIdentity { common: "/tmp/soda-git-history-69c035a2-de47-4072-b855-11a6860fb7d7/checkout/.git", worktree: "/tmp/soda-git-history-69c035a2-de47-4072-b855-11a6860fb7d7/checkout/.git" })]
 right: [None, None]


failures:
    runtime::git_history::tests::graph_worktree_identity_distinguishes_corrupt_configuration_from_nonmembership
    runtime::git_history::tests::graph_worktree_identity_ignores_bare_and_metadata_only_directories
    runtime::git_history::tests::graph_worktree_identity_preserves_a_literal_carriage_return_in_the_metadata_name

test result: FAILED. 2 passed; 3 failed; 0 ignored; 0 measured; 1308 filtered out; finished in 0.04s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

修正後のGit関連36件を確認した。第2回点検の残指摘は0件。
