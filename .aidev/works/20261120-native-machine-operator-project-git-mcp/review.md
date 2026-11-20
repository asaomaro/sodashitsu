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

### T2のタスク点検

既存のCLI型と通信・応答照合にGitの四操作を結線した。点検を受け、既存の型が正規化するテキストで、内側のGitの上限95%以上、外側の以前の上限を越える有効な応答を確認するケースにした。再点検は指摘0件。以前の上限へ一時的に戻すと OutputLimit で失敗し、復元を cmp で確認した。MCPのRust11件が通過した。

```text
running 1 test

thread 'work_mcp::tests::git::mcp_wraps_a_large_valid_git_diff_in_one_response' (2104078) panicked at crates/sodactl/src/work_mcp/tests.rs:192:48:
called `Result::unwrap()` on an `Err` value: Custom { kind: Other, error: OutputLimit }
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
test work_mcp::tests::git::mcp_wraps_a_large_valid_git_diff_in_one_response ... FAILED

failures:

failures:
    work_mcp::tests::git::mcp_wraps_a_large_valid_git_diff_in_one_response

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 41 filtered out; finished in 0.26s

error: test failed, to rerun pass `-p sodactl --bin sodactl`
```

### T3の予備検証

実stdioのファイル・Git試験2件が通過した。GitはBの正常結果、B由来の拒否、1バイト公開後のEOFを別接続で再現し、同じJSON-RPC IDでそれぞれ失効または不完全な応答の型付きエラーを確認した。同梱CLI子の終了待ちは10秒で打ち切って回収する。実OpenSSHでは両SDKの4実PTYで通常Bと同梱CLIからの四操作を照合し、Aの別ルートと実cwdの別Git、Bの隣接作業状態と混在コミットを除いた。通常ペインと切断後も同じプロセスで動作しているペインのGit要求は同じIDで拒否した。

### 横断点検

MCPの実SSH試験に path と staged の省略時の全体未ステージ差分を追加した。Bの通常経路とCLIの既定出力に照合し、隣接変更の除外と切断後・通常ペインでの拒否を同じ問い合わせでも検証する。独立再点検は指摘0件。

## 最終独立レビュー R1

固定Bへの中継、書き込み時の認可、部分終了、既存CLIと同じ型・出力予算、両SDKの4実PTYと既存file/execの回帰を照合した。実行証跡のSHA-256は生ログと一致する。必須・推奨・任意の指摘は0件。
