# テスト結果 — ワークスペースの整理

## T1 gate R1

Root `run-command.py workspace-organization-t1-rust-v1 python3 .../run-owned.py .../t1-rust-v1.json`。fmt check成功、domain integration operationsの対象2件pass、protocol1件pass、server対象5件は4pass/1fail。exit101、299.547秒。immutable log SHA256 ecdfa064070a28addd848e75d503b2a464e38ecac4aa78940ca38f103f106377。

## 失敗の証跡（修正前）

実際のコマンドは上記jobに記録した `cargo test --release --locked -p sodashitsu-protocol -p sodashitsu-server --lib workspace_organization`。全生logはimmutable receipt/logへ保存し、以下は失敗したserver runnerの生出力（末尾空白だけ除去）。compile警告の重複転載はしない。

```text
     Running unittests src/lib.rs (target/release/build/sodashitsu-server/e853702381e121cd/out/sodashitsu_server-e853702381e121cd)

running 5 tests
test runtime::bridge::dispatch::workspace_organization_tests::workspace_organization_is_not_a_bridge_route ... ok
test runtime::panes::hub::workspace_organization::tests::workspace_organization_save_classification ... ok
test runtime::bridge::service_tests::workspace_organization_web_arrangement_plan_and_transfer_reject_bridge_fixed_grant ... ok
test runtime::bridge::local_tui::tests::workspace_management::workspace_organization_http_auth_stale_and_caller_drop ... ok
test runtime::bridge::local_tui::tests::workspace_management::workspace_organization_revoked_session_after_acceptance_is_unknown ... FAILED

failures:

---- runtime::bridge::local_tui::tests::workspace_management::workspace_organization_revoked_session_after_acceptance_is_unknown stdout ----

thread 'runtime::bridge::local_tui::tests::workspace_management::workspace_organization_revoked_session_after_acceptance_is_unknown' (173980) panicked at crates/server/src/runtime/bridge/local_tui/tests/workspace_management.rs:610:14:
called `Result::unwrap()` on an `Err` value: reqwest::Error { kind: Request, url: "http://127.0.0.1:40375/api/v1/workspace-organization", source: TimedOut }
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace

thread 'runtime::bridge::local_tui::tests::workspace_management::workspace_organization_revoked_session_after_acceptance_is_unknown' (173980) panicked at crates/server/src/runtime/bridge/local_tui/tests/workspace_management.rs:619:10:
called `Result::unwrap()` on an `Err` value: reqwest::Error { kind: Request, url: "http://127.0.0.1:40375/api/v1/logout", source: TimedOut }


failures:
    runtime::bridge::local_tui::tests::workspace_management::workspace_organization_revoked_session_after_acceptance_is_unknown

test result: FAILED. 4 passed; 1 failed; 0 ignored; 0 measured; 1569 filtered out; finished in 6.06s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

保存を一時停止したままlogout応答完了を待ったfixtureが時間切れ。rootがhttp.rs431とauth/worker.rs396を直読し、logoutは認証から除外後に同じ保存系の完了を待つことを確認した。logoutを同時実行し実際の失効を観測後に保存を解放する試験順へ直す。製品コードの変更とは区別し、修正前の生失敗をここに残す。

## 起動確認（smoke）

T3の正式結合待ち。

## 未検証の穴

T1は完了。T2/T3と正式結合は未完了。TTLの実時計経過そのものは試験を増やさず、実logoutの失効で認証を検証した。

## 新group UUID variant回帰RED（製品修正前）

rootがtest-only追加後、旧domain製品コードのまま対象1件を実行して失敗を確認。exit101/4.413秒、receipt workspace-organization-t1-uuid-red-v1、SHA256 7373925eac07b0238508adbe26b2505accecfd4d9db1fad6fd41a58fad3ecfef。

```text
PRIVATE_ENVIRONMENT /tmp/soda-workspace-organization-t1-uuid-red-v1-72vwb2a_
RUN ["/home/asaomaro/.cargo/bin/cargo", "test", "--release", "--locked", "-p", "sodashitsu-domain", "--test", "operations", "workspace_organization_rejects_non_rfc"]
   Compiling sodashitsu-domain v0.1.0 (/workspaces/sodashiitsu-rust/crates/domain)
    Finished `release` profile [optimized] target(s) in 4.22s
     Running tests/operations.rs (target/release/build/sodashitsu-domain/da4453c83cda87eb/out/operations-da4453c83cda87eb)

running 1 test
test workspace_organization_rejects_non_rfc_v4 ... FAILED

failures:

---- workspace_organization_rejects_non_rfc_v4 stdout ----

thread 'workspace_organization_rejects_non_rfc_v4' (174868) panicked at crates/domain/tests/operations.rs:897:5:
assertion failed: matches!(doc.plan(Edit::WorkspaceOrganization(OrganizationEdit::CreateGroup
    { group_id, label: "invalid variant".into(), }), 1,),
    Err(EditError::InvalidInput))
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    workspace_organization_rejects_non_rfc_v4

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 13 filtered out; finished in 0.00s

error: test failed, to rerun pass `-p sodashitsu-domain --test operations`
```

## T1 修正後の対象検証

fmt checkとdomain3件、失効後の受理済み保存1件が成功。receipt workspace-organization-t1-fixes-green-v1 exit0/290.802秒、SHA256 2248bf7ab203d1c5ec4cf9ddcbbf9971fb52f5e228108894b681456f6bc88455。修正前RED1件と同じdomain回帰がGREEN。T1 uniqueはdomain3+protocol1+server5=**9件**。先行protocol1/他server4の成功は、変更した非RFC-v4の新規作成拒否とtest-only logout順以外の経路に関係しないため保持し、再実行回数を加算しない。metadata保存と通常HTTP失効の実動作、caller drop後の保存、bridge拒否、本文上限を対象範囲で確認した。
