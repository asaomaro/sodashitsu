# 検証 — 操作元の担当から接続先の本文を読む

## Bの専用通信

旧11件を含む専用通信の15件が通過した。読取りID、run、依頼、相対位置の共通相関、閉じた文書、64KiBのエスケープ本文とパスの限界を確認した。要求・応答のDebugで本文、引受と運用内部runを伏せる。

開発用出力が通常のrun UUIDを含む修正前は追加の回帰試験が失敗した。

```text
running 1 test
test machine_operator::project_read::tests::project_read_request_is_closed_and_redacts_the_claim ... FAILED

failures:

---- machine_operator::project_read::tests::project_read_request_is_closed_and_redacts_the_claim stdout ----

thread 'machine_operator::project_read::tests::project_read_request_is_closed_and_redacts_the_claim' (1792510) panicked at crates/tasks/src/machine_operator/project_read.rs:204:9:
assertion failed: !format!("{decoded:?}").contains(&request.query.run_id.to_string())
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    machine_operator::project_read::tests::project_read_request_is_closed_and_redacts_the_claim

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 50 filtered out; finished in 0.00s

error: test failed, to rerun pass `-p sodashitsu-tasks --lib`
```

## Bの現行プロジェクト

Bの対象3件と追加指示回帰15件が通過した。別Actor・別run・別claim、越境リンクと上限超過を拒否した。取得後に物理PJを置き換えると本文を捨て、同じ場所に元のPJを戻しても古い権限を採用しなかった。最終の物理照合だけを外すと、置換後にも本文を含む応答を返して失敗した。

```text
running 1 test
test runtime::tasks::hub_tests::operator_project_read_discards_buffered_text_and_retires_a_replaced_project ... FAILED

failures:

---- runtime::tasks::hub_tests::operator_project_read_discards_buffered_text_and_retires_a_replaced_project stdout ----

thread 'runtime::tasks::hub_tests::operator_project_read_discards_buffered_text_and_retires_a_replaced_project' (1831792) panicked at crates/server/src/runtime/tasks/hub_tests.rs:2183:23:
called `Result::unwrap_err()` on an `Ok` value: ProjectRead(Reply { query: Query { workspace_id: Id(726b4cc4-75fb-4e37-a44b-c399b4347bf0), request_id: Id(6735f690-a14b-4f5d-9854-a03d589e6d1e), run_id: PromptRunId([redacted]), read_id: Id(c92f494d-bba0-4962-bbcc-0562475a6b34), path: Path(RelativePath { bytes: 8, .. }) }, text_bytes: 16 })
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    runtime::tasks::hub_tests::operator_project_read_discards_buffered_text_and_retires_a_replaced_project

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 790 filtered out; finished in 0.02s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

## Aの対象実行と枠の回収

Aの対象9件は成功した。Bで本文取得後に呼出元を取り消した場合と、Aの応答送信後でRelayのチャネル回収を止めた場合を別々に観測した。Relayの通信タスクが枠を保持しない時は、Bの処理中にも本来は拒否する3件目を受け付けた。

```text
running 1 test

thread 'runtime::machines::scope::tests::machine_launch::launch_machine_request_once_in_a_private_local_pty' (1892676) panicked at crates/server/src/runtime/machines/scope/tests/machine_launch.rs:186:5:
assertion failed: matches!(broker.project_access(target), Err(Error::Busy))
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace

thread 'tokio-rt-worker' (1892683) panicked at crates/server/src/runtime/tasks/tests.rs:26:59:
called `Result::unwrap()` on an `Err` value: Disconnected
test runtime::machines::scope::tests::machine_launch::launch_machine_request_once_in_a_private_local_pty ... FAILED

failures:

failures:
    runtime::machines::scope::tests::machine_launch::launch_machine_request_once_in_a_private_local_pty

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 790 filtered out; finished in 0.22s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

## 実行内ソケットとCLI

最終の接続先本文コーデック2件、B側本文経路3件、AとBの起動・現行runの対象9件が成功した。実ソケットで現行の担当から本文を受け、通常pane、形式不正な本文、二件目の要求を拒否した。最大本文はローカルのJSON往復でも確認。受付時刻から8秒の期限をAのソケット・RelayとCLIで適用する。

## 隔離した実OpenSSHと同梱CLIの事前検証

開発用の実A/B・実OpenSSH・実PTYとRust CLIで、RustとNode.jsの各拡張から二つずつ起動した。Aの作業ディレクトリにも同名の別内容を置き、4つのPTYでBの64KiBテキストだけを返した。run・capability違い、通常環境、相対パスと上限違反、追加行、停止、元拡張ペイン終了、物理PJ置換と復元、管理操作による回線停止を拒否した。

```json
{"actual_open_ssh_project_read": true, "sdk_runs": ["rust", "node", "rust", "node"], "utf8_bytes": 65536, "stopped_pane_denied": true, "closed_app_denied": true, "physical_replacement_denied": true, "disconnected_denied": true}
```
