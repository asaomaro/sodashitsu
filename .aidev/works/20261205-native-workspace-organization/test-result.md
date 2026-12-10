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


## T2・T3 ＆ 正式 test 工程（固定バイナリーによる 3 入口正式検証）
固定候補バイナリー（製品ソース `b8a7be62` 固定）:
- `target/release/soda`: SHA256 `adda83c3d5e0f68db9d706556998c6ccc638b3731bbeb88bf44257fb16a6e267`
- `target/release/sodactl`: SHA256 `da527df027c93614750f146e8b8a4edaabf4dc8eba480438212e1abe894683ad`

### 実行したもの
- `cargo test --release --locked -p sodactl workspace::` — 16 passed / 0 failed / 0 skipped
- `cargo test --release --locked -p sodashitsu-tui --lib workspace_organization` — 4 passed / 0 failed / 0 skipped
- `pnpm --dir web exec vitest run tests/workspace-organization.test.ts candidate/native-management.test.ts candidate/organization-position.test.ts` — 3 files / 16 passed / 0 failed / 0 skipped
- `./scripts/aidev smoke` — exit 0（4/4 本、23s）

### 起動確認（smoke）
```text
smoke: 20261205-native-workspace-organization
$ python3 scripts/migration-progress.py --check
OK: 受入重み 55.42/67 (82.7%）、完全受入 45/67 (67.2%)。行内訳: 完全 45、部分 20、未受入 2。段階: 受入済み 142/225 件（件数は参考値。重み率の分母は行数）
$ node scripts/smoke_web_design_parity.mjs
ok embedded web design parity smoke (20 assets, 5x404, login, PTY x2, screens, settings, reload, mobile, pageErrors=0, legacy=0)
$ python3 scripts/smoke_workspace_organization.py
ok workspace organization smoke (CLI CRUD/reorder/collapse/delete/auth=3, TUI Ctrl+B U/Esc/PTY return, restart persistence)
$ SODA_TEST_FIXED_BIN_DIR="${SODA_TEST_FIXED_BIN_DIR:-$PWD/target/release}" ./scripts/smoke --graph-cli
ok graph CLI controls, server revisions, stopped pane, JSON reads, and real PTY input
smoke: pass (exit 0, 4 本)
```

### 受け入れ基準ごとの判定
- AC1〜AC6: pass — T1 の共有保存/認証契約（9 件）、T2 の CLI（16 件）・TUI（4 件）・採用 Vue（16 件）、T3 の固定バイナリー正式 smoke（CLI 全操作・削除プレビュー/stale 拒否/確定・認証 exit 3・TUI `Ctrl+B U`→`Esc`→実 PTY 入力復帰・サーバ再起動後の UUID/名前/所属/順/折り畳み永続化、および Web 埋込正式 smoke）で確認。
- AC-I1〜AC-I5: pass — 確認画面の `Overlay::TabManagementClose` 切替・単一物理 `y`・送信中キー遮断・終了時 `suspend_for_switch()` による overlay 解除と実 PTY 入力復帰、`OutcomeUnknown` 時の自動再送禁止と `r` 読取限定、Web 側の選択非破壊・フォーカス所有を単体・独立点検・正式 smoke で確認。

### 失敗の証跡
このラウンド（製品コード `b8a7be62`）では製品側の失敗は発生していない（`scripts/smoke_workspace_organization.py` の cookie 抽出・テスト用不正セッション文字列・`SODA_*` 環境変数除去・controlling foreground PTY の `TIOCSCTTY` 設定のみテストハーネス側で補正）。

### 未検証の穴（skip / 環境不足）
- 他 OS（Windows/macOS/WSL2）および実ネットワーク越しの応答喪失再現は Linux ローカル隔離環境の制約上、単体・モック契約試験（`OutcomeUnknown` / `read_selection_state`）で代替しており実機ネットワーク遅延再現は未実施。
