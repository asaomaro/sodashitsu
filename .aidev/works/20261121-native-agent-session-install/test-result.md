# 検証 · 標準履歴登録

## T1 · 登録要求と結果

相対PJを拒否する前は、次の入力境界の試験が失敗した。

```text
running 1 test
test agent_transfer::tests::install_uses_the_existing_export_manifest_and_receipt ... FAILED

failures:

---- agent_transfer::tests::install_uses_the_existing_export_manifest_and_receipt stdout ----

thread 'agent_transfer::tests::install_uses_the_existing_export_manifest_and_receipt' (1276308) panicked at crates/protocol/src/agent_transfer/tests.rs:339:9:
assertion failed: Install::parse(bad).is_err()
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    agent_transfer::tests::install_uses_the_existing_export_manifest_and_receipt

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 69 filtered out; finished in 0.00s

error: test failed, to rerun pass `-p sodashitsu-protocol --lib`
```

修正後はprotocolライブラリー70件、frames 5件、native JSON 9件が成功。固定TypeScript版の両エンジンの引数列と、現在PJ・案内・会話IDの境界を観測した。

## T2 · 原文の照合とcwd変換

書換え対象外の同名メンバーを一つにまとめてしまうマップ方式を、実レコード状の負例が検出した。

```text
running 1 test
test source::export::tests::rewrite_preserves_repeated_members_in_claude_rows_and_codex_payloads ... FAILED

failures:

---- source::export::tests::rewrite_preserves_repeated_members_in_claude_rows_and_codex_payloads stdout ----

thread 'tokio-rt-worker' (1285017) panicked at crates/agent-usage/src/source/export/tests.rs:689:13:
Claude: {"cwd":"/moved","marker":2,"sessionId":"11111111-1111-4111-8111-111111111111"}

note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace

thread 'source::export::tests::rewrite_preserves_repeated_members_in_claude_rows_and_codex_payloads' (1285016) panicked at crates/agent-usage/src/source/tests.rs:42:42:
Error { kind: WorkerPanic, stage: Operation, os_code: None, effect: None, cleanup_incomplete: false }


failures:
    source::export::tests::rewrite_preserves_repeated_members_in_claude_rows_and_codex_payloads

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 45 filtered out; finished in 0.00s

error: test failed, to rerun pass `-p sodashitsu-agent-usage --lib`
```

修正後のagent-usageは47件成功。固定版の両エンジン、窓をまたぐUTF-8、原文SHA-256、重複メンバー、変更対象外の値、64MiBの受理と1バイト超の拒否を確認した。入力ファイルの原文は各実行前後で一致した。
