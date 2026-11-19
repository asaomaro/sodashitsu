# テスト結果 — 接続先Bの既存ファイル編集

## T1 共通の保存枠

通常ファイルサービス40件が通過した。他の所有者が共通の保存枠を持つ間に、通常の読み取りは元本文を返し、通常保存は待機状態を保った。枠を戻すと一回だけ書き換えて枠を回収した。受け付け側の枠の判定を外す負対照では、枠占有中に保存が完了して失敗した。

```text
   Compiling sodashitsu-tasks v0.1.0 (/workspaces/sodashiitsu-rust/crates/tasks)
   Compiling sodashitsu-server v0.1.0 (/workspaces/sodashiitsu-rust/crates/server)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 54.10s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-server/693ceeb5c4ef5d85/out/sodashitsu_server-693ceeb5c4ef5d85)

running 1 test
test runtime::files::tests::writes::shared_workspace_write_slot_preserves_queued_writes_and_allows_reads ... FAILED

failures:

---- runtime::files::tests::writes::shared_workspace_write_slot_preserves_queued_writes_and_allows_reads stdout ----

thread 'runtime::files::tests::writes::shared_workspace_write_slot_preserves_queued_writes_and_allows_reads' (2797064) panicked at crates/server/src/runtime/files/tests/writes.rs:54:5:
assertion `left == right` failed
  left: Saved
 right: Queued
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    runtime::files::tests::writes::shared_workspace_write_slot_preserves_queued_writes_and_allows_reads

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 796 filtered out; finished in 0.01s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

## T2 専用の通信文書

既存operatorを含む22件が通過した。UTF-8の512 KiB全部を6倍にエスケープし、1024バイトの編集位置を合わせて要求と読み取り応答で往復した。超過、余分・重複欄、異なる依頼・run・版・票を拒否した。保存成功の応答の版を同じ要求本文と照合した。読み取りIDを検査しない負対照では、別のIDの読み取り結果を受け入れて失敗した。

```text
   Compiling sodashitsu-tasks v0.1.0 (/workspaces/sodashiitsu-rust/crates/tasks)
warning: unused variable: `read_id`
   --> crates/tasks/src/machine_operator/project_edit.rs:305:21
    |
305 |                     read_id,
    |                     ^^^^^^^ help: try ignoring the field: `read_id: _`
    |
    = note: `#[warn(unused_variables)]` (part of `#[warn(unused)]`) on by default

warning: unused variable: `expected_id`
   --> crates/tasks/src/machine_operator/project_edit.rs:310:30
    |
310 |                     read_id: expected_id,
    |                              ^^^^^^^^^^^ help: if this is intentional, prefix it with an underscore: `_expected_id`

warning: `sodashitsu-tasks` (lib test) generated 2 warnings (run `cargo fix --lib -p sodashitsu-tasks --tests` to apply 2 suggestions)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 4.60s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-tasks/a7a333752b776abe/out/sodashitsu_tasks-a7a333752b776abe)

running 1 test
test machine_operator::project_edit::tests::project_edit_replies_require_the_same_scope_versions_and_document ... FAILED

failures:

---- machine_operator::project_edit::tests::project_edit_replies_require_the_same_scope_versions_and_document stdout ----

thread 'machine_operator::project_edit::tests::project_edit_replies_require_the_same_scope_versions_and_document' (2801753) panicked at crates/tasks/src/machine_operator/project_edit/tests.rs:150:9:
read_id
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    machine_operator::project_edit::tests::project_edit_replies_require_the_same_scope_versions_and_document

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 57 filtered out; finished in 0.00s

error: test failed, to rerun pass `-p sodashitsu-tasks --lib`
```

## T3 現行の依頼に結び付く保存と結果

接続先作業先の9件と通常ファイルサービスの40件が通過した。別Actor・run・引受・位置を拒否し、保存枠不足では票が未消費のままだった。受け付けた本文は一度だけ書き換え、同じ本文の再送は確定した状態を返し、異なる内容は競合を返した。物理PJの差し替えは元と置換先への書き込みを拒否した。最終コミット直前に認証を失効させると元の本文とファイル状態を保ち、枠と一時ファイルを回収した。最終の権限照合を外した負対照では書き換えが起きて失敗した。

```text
   Compiling sodashitsu-server v0.1.0 (/workspaces/sodashiitsu-rust/crates/server)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 53.52s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-server/693ceeb5c4ef5d85/out/sodashitsu_server-693ceeb5c4ef5d85)

running 1 test
test runtime::tasks::hub_tests::operator_edit::operator_project_edit_reauthorizes_before_replacement_and_releases_the_writer ... FAILED

failures:

---- runtime::tasks::hub_tests::operator_edit::operator_project_edit_reauthorizes_before_replacement_and_releases_the_writer stdout ----

thread 'runtime::tasks::hub_tests::operator_edit::operator_project_edit_reauthorizes_before_replacement_and_releases_the_writer' (4080871) panicked at crates/server/src/runtime/tasks/hub_tests/operator_edit.rs:334:5:
assertion `left == right` failed
  left: [110, 101, 119]
 right: [111, 114, 105, 103, 105, 110, 97, 108]
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    runtime::tasks::hub_tests::operator_edit::operator_project_edit_reauthorizes_before_replacement_and_releases_the_writer

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 799 filtered out; finished in 0.06s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

## T4 端末の専用チャネルと本文の受付

ブリッジの15件が通過した。接続先の端末Actorの専用チャネルでだけ3入口を受理した。既存の汎用HTTP、公開HTTP、Summary役割は拒否した。読取りと状態の4 KiB、保存だけの大きな入力枠、本文の受付枠が満杯の際の429、低速な入力の408と回収を実チャネルで確認した。受信期限を8秒に戻す負対照は、4秒以内に408と回収を得られず失敗した。

```text
   Compiling sodashitsu-server v0.1.0 (/workspaces/sodashiitsu-rust/crates/server)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 46.92s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-server/693ceeb5c4ef5d85/out/sodashitsu_server-693ceeb5c4ef5d85)

running 1 test
test runtime::bridge::service_tests::operator_project_edit_routes_have_dedicated_roles_and_body_limits ... FAILED

failures:

---- runtime::bridge::service_tests::operator_project_edit_routes_have_dedicated_roles_and_body_limits stdout ----

thread 'runtime::bridge::service_tests::operator_project_edit_routes_have_dedicated_roles_and_body_limits' (4112952) panicked at crates/server/src/runtime/bridge/service_tests.rs:1089:6:
slow edit body should expire before the channel's ordinary deadline: Elapsed(())
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    runtime::bridge::service_tests::operator_project_edit_routes_have_dedicated_roles_and_body_limits

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 800 filtered out; finished in 4.16s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

## T5 実OpenSSHで接続したBの編集

システムOpenSSHからBの専用チャネルを開き、実RustとNode.jsの拡張が出した依頼を使った。512 KiBの本文を最大エスケープで読み取り、同じ大きさを保存した。Node.jsの依頼でもUTF-8とCRLFを保持した。受付応答を読む前に実ファイルの更新を観測し、同じ票の状態から保存結果を読み取った。別の端末Actor・runと元位置の不一致、通常のチャネル、上限超過、同じ内容で作り直したファイルを拒否した。再送は確定済みの状態を返し、実ファイルを上書きしなかった。
