# テスト結果: 通常 TUI のタブ管理

## 状態

関連 Rust 108 件、新規実 TTY 9 経路、既存の移動・ズーム・分割 16 経路が最終候補で合格。別 worktree の aidev smoke と cross は合格。独立最終レビューは R1 の記録 should 1 件を修正し、R2 残指摘 0 件。work 全体の着地へ進む。ログ・終了コード・ソース凍結記録は `.git/aidev-notification-fixtures/tui-tab-management-primary/`。

## 失敗の証跡

### 初回 protocol テストのビルド

protocol 単独では UUID v4 生成 feature がなく、新規テストの生成呼出しがビルドできなかった。テストに固定 UUID を使って修正した。製品依存や feature は追加していない。完全な原出力は `protocol-positive-v1.log`、argv/exit は同名 JSON。

```text
   Compiling sodashitsu-protocol v0.1.0 (/workspaces/sodashiitsu-rust/crates/protocol)
error[E0599]: no associated function or constant named `new_v4` found for struct `uuid::Uuid` in the current scope
   --> crates/protocol/src/local_tui.rs:240:61
    |
240 | ...   let focus = serde_json::json!({"workspace_id":Uuid::new_v4(),"tab_id":Uuid::new_v4(),"pane_id":Uuid::new_v4(),"layout_digest"...
    |                                                           ^^^^^^ associated function or constant not found in `uuid::Uuid`
    |
```

### 余分な JSON 項目の拒否

単純 variant では enum の `deny_unknown_fields` だけで余分な項目を拒否できなかった。空の struct variant へ変えて wire 形式を維持した。

```text
   Compiling sodashitsu-protocol v0.1.0 (/workspaces/sodashiitsu-rust/crates/protocol)
    Finished `release` profile [optimized] target(s) in 10.43s
     Running unittests src/lib.rs (target/release/build/sodashitsu-protocol/c70d7e4cf33d67fd/out/sodashitsu_protocol-c70d7e4cf33d67fd)

running 4 tests
test local_tui::tests::accepts_only_a_bounded_exact_loopback_bootstrap ... ok
test local_tui::tests::binds_both_intents_to_the_exact_server_and_state_identity ... ok
test local_tui::tests::rejects_unknown_versions_intents_and_lengths ... ok
test local_tui::tests::management_wire_rejects_unknown_fields_and_outcomes ... FAILED

failures:

---- local_tui::tests::management_wire_rejects_unknown_fields_and_outcomes stdout ----

thread 'local_tui::tests::management_wire_rejects_unknown_fields_and_outcomes' (609328) panicked at crates/protocol/src/local_tui.rs:245:9:
assertion failed: serde_json::from_value::<TabManagementRequest>(bad).is_err()
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    local_tui::tests::management_wire_rejects_unknown_fields_and_outcomes

test result: FAILED. 3 passed; 1 failed; 0 ignored; 0 measured; 149 filtered out; finished in 0.00s

error: test failed, to rerun pass `-p sodashitsu-protocol --lib`
```

### TUI 拡張メソッドの可視性

親 module から呼ぶ拡張メソッドを `pub(super)` に修正。以下は Cargo JSON 原ログ内のコンパイラー rendered 診断。完全な原出力は `tests-build-v2.log`。

```text
error[E0624]: method `manage_displayed_tab` is private
   --> crates/tui/src/view/tab.rs:870:46
    |
870 |                     if let Some(exit) = self.manage_displayed_tab(key).await? {
    |                                              ^^^^^^^^^^^^^^^^^^^^ private method
    |
   ::: crates/tui/src/view/tab/tab_management.rs:94:5
    |
 94 |     async fn manage_displayed_tab(&mut self, key: TabManagementKey) -> Result<Option<Exit>, Error> {
    |     ---------------------------------------------------------------------------------------------- private method defined here

error[E0624]: method `tab_management_supported` is private
    --> crates/tui/src/view/tab.rs:1289:49
     |
1289 |             Action::TabManagement(key) if !self.tab_management_supported() => {
     |                                                 ^^^^^^^^^^^^^^^^^^^^^^^^ private method
     |
    ::: crates/tui/src/view/tab/tab_management.rs:85:5
     |
  85 |     fn tab_management_supported(&self) -> bool {
     |     ------------------------------------------ private method defined here

error[E0624]: method `tab_management_supported` is private
    --> crates/tui/src/view/tab.rs:1191:47
     |
1191 |             Action::TabManagement(_) if !self.tab_management_supported() => false,
     |                                               ^^^^^^^^^^^^^^^^^^^^^^^^ private method
     |
    ::: crates/tui/src/view/tab/tab_management.rs:85:5
     |
  85 |     fn tab_management_supported(&self) -> bool {
     |     ------------------------------------------ private method defined here

```

## 実行したもの

| 検証 | 合格 | 失敗 | 省略 |
| --- | ---: | ---: | ---: |
| protocol local_tui（保存済み v3） | 4 | 0 | 0 |
| TUI 関連（保存済み v11） | 95 | 0 | 0 |
| server private bridge・結果分類（保存済み v3、対象 source 不変） | 9 | 0 | 0 |
| タブ管理の実 TTY（candidate-v11 / fixture v12） | 9 | 0 | 0 |
| 既存の移動・ズーム・分割（candidate-v11） | 16 | 0 | 0 |

合計 133 個の検証単位。Rust のケースと名前付き TTY シナリオを数え、同じ正例の再実行、負対照、画面のフレーム数は足さない。別 worktree の aidev 起動確認も合格。同じ 9 経路の再実行は unique 件数へ加算しない。

## 起動確認（smoke）

コミット `723693ca` の別 worktree で、凍結 v12 の全 25 ファイルを照合し、同じ固定候補 v11 を起動した。Cargo/Web build の再実行なし。親の smoke 設定は一時的に対象の外部起動だけへ絞り、実 cmp 0・SHA/mode 一致で復元した。 [記録](evidence/formal-smoke.json)

```text
smoke: 20261129-native-tui-tab-management
$ cd /workspaces/sodashiitsu-rust-tui-tab-management-smoke-723693ca && ./scripts/smoke --tui-tab-management
ok default: add, rename twice, cancel, close and same-run return
READY initial pane_ack request {'pane_id': '5177b7f2-8f28-472f-b1fd-4af0fe5a3616', 'run_id': 'e47761f4-e5b0-4473-9531-9787a5c9357b', 'sequence': '1'}
READY raw PTY fence received GIT_READY_f37b399fc45c40ee8cca21df2964caf7 baseline bytes 42
ok explicit: add, rename twice, cancel, close and same-run return
READY initial pane_ack request {'pane_id': 'f461ca1e-93be-45f8-94b4-49f267cc633d', 'run_id': 'e0d6d076-cf57-48f8-992f-3e5e6539fcfa', 'sequence': '1'}
READY raw PTY fence received GIT_READY_8aec169534214840965f110087c175a8 baseline bytes 42
ok lost-add-reply: applied once, reported unknown, and child remained selectable
READY initial pane_ack request {'pane_id': 'fc35807b-a967-486f-8c45-cde325ffad3d', 'run_id': '4fbfc55d-7eae-414e-ad4e-8182cab0459a', 'sequence': '1'}
READY raw PTY fence received GIT_READY_a72f44eb20f344368292fca0147258c6 baseline bytes 42
ok spawn-rejection: add rejected and original run remained usable
ok persistence: saved tab UUID and name after a separate server restart
ok last-tab: normal exit without recreating a workspace
ok stopped tab: rename saved without starting its pane
ok fixed tab: management refused without a request
ok remote: tab management refused without a remote request
smoke: pass (exit 0)
```

## 未検証の穴

別 worktree の起動と cross は完了。独立最終レビュー R2 で残指摘 0 件。実 Close Busy の停止と応答の物理的な結合は直接注入していない。適用後 Busy の分類試験と、既存 topology の停止→Busy 判定の一次読解で照合し、実プロセス終了自体は通常 Close の PID 消滅で確認した。Linux ローカル通常 TUI が今回の受入範囲であり、他 OS や遠隔での構造編集は親台帳の残件を維持する。

## 関連 Rust 検証（受入前）

protocol 4 件、TUI 関連 94 件、server 関連 9 件の計 107 件が合格。TUI の focus 修正後も同じ 94 件を再実行したが、重複計上しない。この段階では実 TTY 未実施。後の最終候補では上表の 9 経路を確認した。

## 負対照と復元の原出力

### negative-protocol-unit

故意に条件を外した release ビルドで、対象 assertion の失敗を観測した。コンパイル失敗を検出成功に数えていない。完全なビルド出力・mutation patch は一次記録に保存。

```text
$ /home/asaomaro/.cargo/bin/cargo test --release --locked -p sodashitsu-protocol --features json --lib management_wire_rejects_unknown_fields_and_outcomes
running 1 test
test local_tui::tests::management_wire_rejects_unknown_fields_and_outcomes ... FAILED

failures:

---- local_tui::tests::management_wire_rejects_unknown_fields_and_outcomes stdout ----

thread 'local_tui::tests::management_wire_rejects_unknown_fields_and_outcomes' (642777) panicked at crates/protocol/src/local_tui.rs:245:9:
assertion failed: serde_json::from_value::<TabManagementRequest>(bad).is_err()
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    local_tui::tests::management_wire_rejects_unknown_fields_and_outcomes

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 152 filtered out; finished in 0.00s

error: test failed, to rerun pass `-p sodashitsu-protocol --lib`
```

復元と同じ保存済み正例の結果:

```json
{
  "argv": [
    "/home/asaomaro/.cargo/bin/cargo",
    "test",
    "--release",
    "--locked",
    "-p",
    "sodashitsu-protocol",
    "--features",
    "json",
    "--lib",
    "management_wire_rejects_unknown_fields_and_outcomes"
  ],
  "negative_exit": 101,
  "cmp_exit": 0,
  "restored_sha256": "8f87c4b1fac98cb18a1aefed78a8692da333d5e68150e48f8c7cecb7295f5aa6",
  "positive_sha256": "8f87c4b1fac98cb18a1aefed78a8692da333d5e68150e48f8c7cecb7295f5aa6",
  "restored_mode": "0o644",
  "backup_mode": "0o644",
  "positive_argv": [
    "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-tab-management-primary/positive-v3/protocol-tests",
    "management_wire_rejects_unknown_fields_and_outcomes",
    "--test-threads=1"
  ],
  "positive_exit": 0,
  "elapsed": 8.85279393196106
}
```

```text

running 1 test
test local_tui::tests::management_wire_rejects_unknown_fields_and_outcomes ... ok

test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 152 filtered out; finished in 0.00s

```

### negative-protocol-nullable

故意に条件を外した release ビルドで、対象 assertion の失敗を観測した。コンパイル失敗を検出成功に数えていない。完全なビルド出力・mutation patch は一次記録に保存。

```text
$ /home/asaomaro/.cargo/bin/cargo test --release --locked -p sodashitsu-protocol --features json --lib management_wire_rejects_unknown_fields_and_outcomes
running 1 test
test local_tui::tests::management_wire_rejects_unknown_fields_and_outcomes ... FAILED

failures:

---- local_tui::tests::management_wire_rejects_unknown_fields_and_outcomes stdout ----

thread 'local_tui::tests::management_wire_rejects_unknown_fields_and_outcomes' (643874) panicked at crates/protocol/src/local_tui.rs:255:9:
assertion failed: serde_json::from_str::<TabManagementReply>(r#"{"status":"ok","result":{"op":"closed","was_focused":true}}"#).is_err()
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    local_tui::tests::management_wire_rejects_unknown_fields_and_outcomes

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 152 filtered out; finished in 0.00s

error: test failed, to rerun pass `-p sodashitsu-protocol --lib`
```

復元と同じ保存済み正例の結果:

```json
{
  "argv": [
    "/home/asaomaro/.cargo/bin/cargo",
    "test",
    "--release",
    "--locked",
    "-p",
    "sodashitsu-protocol",
    "--features",
    "json",
    "--lib",
    "management_wire_rejects_unknown_fields_and_outcomes"
  ],
  "negative_exit": 101,
  "cmp_exit": 0,
  "sha256": "8f87c4b1fac98cb18a1aefed78a8692da333d5e68150e48f8c7cecb7295f5aa6",
  "backup_sha256": "8f87c4b1fac98cb18a1aefed78a8692da333d5e68150e48f8c7cecb7295f5aa6",
  "mode": "0o644",
  "backup_mode": "0o644",
  "positive_argv": [
    "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-tab-management-primary/positive-v3/protocol-tests",
    "management_wire_rejects_unknown_fields_and_outcomes",
    "--test-threads=1"
  ],
  "positive_exit": 0
}
```

```text

running 1 test
test local_tui::tests::management_wire_rejects_unknown_fields_and_outcomes ... ok

test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 152 filtered out; finished in 0.00s

```

### negative-tui-focus

故意に条件を外した release ビルドで、対象 assertion の失敗を観測した。コンパイル失敗を検出成功に数えていない。完全なビルド出力・mutation patch は一次記録に保存。

```text
$ /home/asaomaro/.cargo/bin/cargo test --release --locked -p sodashitsu-tui --lib managed_child_requires_exact_new_run_and_layout_before_display -- --test-threads=1
running 1 test
test view::tab::machine::ownership_tests::managed_child_requires_exact_new_run_and_layout_before_display ... FAILED

failures:

---- view::tab::machine::ownership_tests::managed_child_requires_exact_new_run_and_layout_before_display stdout ----

thread 'view::tab::machine::ownership_tests::managed_child_requires_exact_new_run_and_layout_before_display' (648255) panicked at crates/tui/src/view/tab/machine/ownership_tests.rs:1178:5:
a later connection snapshot must retain the expected focus
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    view::tab::machine::ownership_tests::managed_child_requires_exact_new_run_and_layout_before_display

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 226 filtered out; finished in 0.00s

error: test failed, to rerun pass `-p sodashitsu-tui --lib`
```

復元と同じ保存済み正例の結果:

```json
{
  "argv": [
    "/home/asaomaro/.cargo/bin/cargo",
    "test",
    "--release",
    "--locked",
    "-p",
    "sodashitsu-tui",
    "--lib",
    "managed_child_requires_exact_new_run_and_layout_before_display",
    "--",
    "--test-threads=1"
  ],
  "negative_exit": 101,
  "cmp_exit": 0,
  "sha256": "763d426816775c8ae4560524c31bc101f0b53918d47e96141bbb81628b1137cd",
  "backup_sha256": "763d426816775c8ae4560524c31bc101f0b53918d47e96141bbb81628b1137cd",
  "mode": "0o644",
  "backup_mode": "0o644",
  "positive_argv": [
    "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-tab-management-primary/positive-v4/tui-tests",
    "managed_child_requires_exact_new_run_and_layout_before_display",
    "--test-threads=1"
  ],
  "positive_exit": 0
}
```

```text

running 1 test
test view::tab::machine::ownership_tests::managed_child_requires_exact_new_run_and_layout_before_display ... ok

test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 226 filtered out; finished in 0.00s

```

### negative-tui-label

故意に条件を外した release ビルドで、対象 assertion の失敗を観測した。コンパイル失敗を検出成功に数えていない。完全なビルド出力・mutation patch は一次記録に保存。

```text
$ /home/asaomaro/.cargo/bin/cargo test --release --locked -p sodashitsu-tui --lib tab_label_state_change_emits_display_metadata_without_changing_runs -- --test-threads=1
running 1 test
test view::tab::machine::ownership_tests::tab_label_state_change_emits_display_metadata_without_changing_runs ... FAILED

failures:

---- view::tab::machine::ownership_tests::tab_label_state_change_emits_display_metadata_without_changing_runs stdout ----

thread 'view::tab::machine::ownership_tests::tab_label_state_change_emits_display_metadata_without_changing_runs' (649189) panicked at crates/tui/src/view/tab/machine/ownership_tests.rs:1135:10:
label-only state change must produce an event for repaint: Elapsed(())
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    view::tab::machine::ownership_tests::tab_label_state_change_emits_display_metadata_without_changing_runs

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 226 filtered out; finished in 2.00s

error: test failed, to rerun pass `-p sodashitsu-tui --lib`
```

復元と同じ保存済み正例の結果:

```json
{
  "argv": [
    "/home/asaomaro/.cargo/bin/cargo",
    "test",
    "--release",
    "--locked",
    "-p",
    "sodashitsu-tui",
    "--lib",
    "tab_label_state_change_emits_display_metadata_without_changing_runs",
    "--",
    "--test-threads=1"
  ],
  "negative_exit": 101,
  "cmp_exit": 0,
  "sha256": "763d426816775c8ae4560524c31bc101f0b53918d47e96141bbb81628b1137cd",
  "backup_sha256": "763d426816775c8ae4560524c31bc101f0b53918d47e96141bbb81628b1137cd",
  "mode": "0o644",
  "backup_mode": "0o644",
  "positive_argv": [
    "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-tab-management-primary/positive-v4/tui-tests",
    "tab_label_state_change_emits_display_metadata_without_changing_runs",
    "--test-threads=1"
  ],
  "positive_exit": 0
}
```

```text

running 1 test
test view::tab::machine::ownership_tests::tab_label_state_change_emits_display_metadata_without_changing_runs ... ok

test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 226 filtered out; finished in 0.00s

```

### negative-server-fault

故意に条件を外した release ビルドで、対象 assertion の失敗を観測した。コンパイル失敗を検出成功に数えていない。完全なビルド出力・mutation patch は一次記録に保存。

```text
$ /home/asaomaro/.cargo/bin/cargo test --release --locked -p sodashitsu-server --lib applied_errors_are_unknown_and_incomplete_shutdown_faults_service -- --test-threads=1
running 1 test
test runtime::panes::hub::tab_management::tests::applied_errors_are_unknown_and_incomplete_shutdown_faults_service ... FAILED

failures:

---- runtime::panes::hub::tab_management::tests::applied_errors_are_unknown_and_incomplete_shutdown_faults_service stdout ----

thread 'runtime::panes::hub::tab_management::tests::applied_errors_are_unknown_and_incomplete_shutdown_faults_service' (656843) panicked at crates/server/src/runtime/panes/tab_management.rs:301:9:
assertion `left == right` failed
  left: Running
 right: Fault
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    runtime::panes::hub::tab_management::tests::applied_errors_are_unknown_and_incomplete_shutdown_faults_service

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 1451 filtered out; finished in 0.00s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

復元と同じ保存済み正例の結果:

```json
{
  "argv": [
    "/home/asaomaro/.cargo/bin/cargo",
    "test",
    "--release",
    "--locked",
    "-p",
    "sodashitsu-server",
    "--lib",
    "applied_errors_are_unknown_and_incomplete_shutdown_faults_service",
    "--",
    "--test-threads=1"
  ],
  "negative_exit": 101,
  "cmp_exit": 0,
  "sha256": "80c35cc54a1827c80149b738bee9de6cff9ba28df82c7e3b6686530809a3f59a",
  "backup_sha256": "80c35cc54a1827c80149b738bee9de6cff9ba28df82c7e3b6686530809a3f59a",
  "mode": "0o644",
  "backup_mode": "0o644",
  "positive_argv": [
    "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-tab-management-primary/positive-v3/server-tests",
    "applied_errors_are_unknown_and_incomplete_shutdown_faults_service",
    "--test-threads=1"
  ],
  "positive_exit": 0,
  "elapsed": 181.0987467765808
}
```

```text

running 1 test
test runtime::panes::hub::tab_management::tests::applied_errors_are_unknown_and_incomplete_shutdown_faults_service ... ok

test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 1451 filtered out; finished in 0.00s

```

### negative-server-displayed-run

故意に条件を外した release ビルドで、対象 assertion の失敗を観測した。コンパイル失敗を検出成功に数えていない。完全なビルド出力・mutation patch は一次記録に保存。

```text
$ /home/asaomaro/.cargo/bin/cargo test --release --locked -p sodashitsu-server --lib manage_tab_checks_proof_and_returns_typed_results -- --test-threads=1
running 1 test
test runtime::bridge::local_tui::tests::manage_tab_checks_proof_and_returns_typed_results ... FAILED

failures:

---- runtime::bridge::local_tui::tests::manage_tab_checks_proof_and_returns_typed_results stdout ----

thread 'runtime::bridge::local_tui::tests::manage_tab_checks_proof_and_returns_typed_results' (661913) panicked at crates/server/src/runtime/bridge/local_tui/tests.rs:727:5:
assertion failed: head.starts_with("HTTP/1.1 409")
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    runtime::bridge::local_tui::tests::manage_tab_checks_proof_and_returns_typed_results

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 1451 filtered out; finished in 0.02s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

復元と同じ保存済み正例の結果:

```json
{
  "argv": [
    "/home/asaomaro/.cargo/bin/cargo",
    "test",
    "--release",
    "--locked",
    "-p",
    "sodashitsu-server",
    "--lib",
    "manage_tab_checks_proof_and_returns_typed_results",
    "--",
    "--test-threads=1"
  ],
  "negative_exit": 101,
  "cmp_exit": 0,
  "sha256": "80c35cc54a1827c80149b738bee9de6cff9ba28df82c7e3b6686530809a3f59a",
  "backup_sha256": "80c35cc54a1827c80149b738bee9de6cff9ba28df82c7e3b6686530809a3f59a",
  "mode": "0o644",
  "backup_mode": "0o644",
  "positive_argv": [
    "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-tab-management-primary/positive-v3/server-tests",
    "manage_tab_checks_proof_and_returns_typed_results",
    "--test-threads=1"
  ],
  "positive_exit": 0,
  "elapsed": 165.35513949394226
}
```

```text

running 1 test
test runtime::bridge::local_tui::tests::manage_tab_checks_proof_and_returns_typed_results ... ok

test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 1451 filtered out; finished in 0.44s

```


## 初回の実 TTY 結合試験

fixture が新タブの見出しだけで待機を終え、子 PTY の完成画面が届く前に PID を調べて失敗した。以下が原出力。保存した `added.screen.json` の本文は初期表示待ちであり、製品が子 PTY を表示できないという判定には使わない。fixture の待機条件を直して同じ固定バイナリを再利用する。

```text
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_tab_management.py", line 579, in <module>
    main(binary, log)
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_tab_management.py", line 564, in main
    run_case(soda, root / 'default', log / 'default', False)
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_tab_management.py", line 179, in run_case
    assert child_pid and child_pid.group(1) != match.group(1)
           ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
AssertionError
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_tab_management.py", line 581, in <module>
    subprocess.run(['unshare', '--user', '--map-root-user', '--mount', '--propagation', 'private',
  File "/usr/lib/python3.12/subprocess.py", line 571, in run
    raise CalledProcessError(retcode, process.args,
subprocess.CalledProcessError: Command '['unshare', '--user', '--map-root-user', '--mount', '--propagation', 'private', '--pid', '--fork', '--kill-child', '--mount-proc', '--net', '/usr/bin/python3', '/workspaces/sodashiitsu-rust/scripts/smoke_terminal_tab_management.py', '/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-tab-management-primary/candidate-v5/soda', '--isolated']' returned non-zero exit status 1.
```

## 保存再起動 fixture の実行順序

通常起動を開く前に、復元済み pane が既に running であることを fixture が要求して失敗した。構成・UUID・名称の復元確認と、通常 TUI 起動後の実行確認を分ける。通常/絶対 state dir の一連操作と受付後応答喪失は、このラウンドで完走した。

```text
ok default: add, rename twice, cancel, close and same-run return
READY initial pane_ack request {'pane_id': 'f47dcd89-24e9-4069-bc4a-056eddc439a3', 'run_id': '4be2924c-9cc7-40d2-b97b-ae05a6bbcf1a', 'sequence': '1'}
READY raw PTY fence received GIT_READY_ee58b5f898e0477084d1ed8e58b6654f baseline bytes 42
ok explicit: add, rename twice, cancel, close and same-run return
READY initial pane_ack request {'pane_id': '387faf53-05f3-4c16-8fdf-19af7601589a', 'run_id': 'ed294fba-db3a-4686-923a-202548808866', 'sequence': '1'}
READY raw PTY fence received GIT_READY_0c014e37534847239fe95df6c90d2bb9 baseline bytes 42
ok lost-add-reply: applied once, reported unknown, and child remained selectable
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_tab_management.py", line 583, in <module>
    main(binary, log)
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_tab_management.py", line 571, in main
    persistence_case(soda, root / 'persistence', log / 'persistence')
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_tab_management.py", line 349, in persistence_case
    assert pane_run(url, cookie, pane) != run
           ^^^^^^^^^^^^^^^^^^^^^^^^^^^
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_default_launch.py", line 94, in pane_run
    assert status == 200 and body["status"] == "running"
           ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
AssertionError
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_tab_management.py", line 585, in <module>
    subprocess.run(['unshare', '--user', '--map-root-user', '--mount', '--propagation', 'private',
  File "/usr/lib/python3.12/subprocess.py", line 571, in run
    raise CalledProcessError(retcode, process.args,
subprocess.CalledProcessError: Command '['unshare', '--user', '--map-root-user', '--mount', '--propagation', 'private', '--pid', '--fork', '--kill-child', '--mount-proc', '--net', '/usr/bin/python3', '/workspaces/sodashiitsu-rust/scripts/smoke_terminal_tab_management.py', '/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-tab-management-primary/candidate-v5/soda', '--isolated']' returned non-zero exit status 1.
```

## 停止状態の fixture 判定

通常/絶対 state dir、応答喪失、保存再起動、最後のタブは完走。停止タブでの改名も画面と保存名は確認したが、fixture が API の停止状態文字列を固定で期待して失敗した。次の原出力と既存 API 定義を照合する。

```text
ok default: add, rename twice, cancel, close and same-run return
READY initial pane_ack request {'pane_id': '4cd58b99-d601-46ef-a76a-05942a28f36b', 'run_id': 'f5e7fac2-e811-476e-9e58-f1f2852b3a49', 'sequence': '1'}
READY raw PTY fence received GIT_READY_7e9a893a78664e97b435d3710557dfa4 baseline bytes 42
ok explicit: add, rename twice, cancel, close and same-run return
READY initial pane_ack request {'pane_id': 'e234aa14-661d-4b60-a642-990cb5988eb6', 'run_id': 'fd6ea244-335e-4218-a6fd-ae521e56ba68', 'sequence': '1'}
READY raw PTY fence received GIT_READY_288d6c115108426a8984cfabc355111e baseline bytes 42
ok lost-add-reply: applied once, reported unknown, and child remained selectable
ok persistence: saved tab UUID and name after a separate server restart
ok last-tab: normal exit without recreating a workspace
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_tab_management.py", line 584, in <module>
    main(binary, log)
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_tab_management.py", line 574, in main
    stopped_case(soda, root / 'stopped', log / 'stopped')
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_tab_management.py", line 443, in stopped_case
    assert code == 200 and status['status'] == 'not_running'
           ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
AssertionError
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_tab_management.py", line 586, in <module>
    subprocess.run(['unshare', '--user', '--map-root-user', '--mount', '--propagation', 'private',
  File "/usr/lib/python3.12/subprocess.py", line 571, in run
    raise CalledProcessError(retcode, process.args,
subprocess.CalledProcessError: Command '['unshare', '--user', '--map-root-user', '--mount', '--propagation', 'private', '--pid', '--fork', '--kill-child', '--mount-proc', '--net', '/usr/bin/python3', '/workspaces/sodashiitsu-rust/scripts/smoke_terminal_tab_management.py', '/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-tab-management-primary/candidate-v5/soda', '--isolated']' returned non-zero exit status 1.
```

## 既存タブ移動の回帰確認・初回

ズームと分割の既存 fixture は合格。タブ移動 fixture は固定タブの入力待ちで失敗したため、起動後の描画/ACK 条件と既存 main の挙動を確認する。

```text
ok old and new runs received no input while the new outer frame was physically blocked
ok relative and numeric tab selections wrapped, kept run IDs and ignored a missing index
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_tab_navigation.py", line 222, in <module>
    main(binary)
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_tab_navigation.py", line 155, in main
    fixture.until(lambda: received(folders[0]) == b"FIXED_TAB")
  File "/workspaces/sodashiitsu-rust/scripts/smoke_machine_ssh.py", line 34, in until
    assert time.monotonic() < deadline, 'private fixture deadline'
           ^^^^^^^^^^^^^^^^^^^^^^^^^^^
AssertionError: private fixture deadline
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_tab_navigation.py", line 224, in <module>
    subprocess.run(["unshare", "--user", "--map-root-user", "--mount", "--net", sys.executable,
  File "/usr/lib/python3.12/subprocess.py", line 571, in run
    raise CalledProcessError(retcode, process.args,
subprocess.CalledProcessError: Command '['unshare', '--user', '--map-root-user', '--mount', '--net', '/usr/bin/python3', '/workspaces/sodashiitsu-rust/scripts/smoke_terminal_tab_navigation.py', '/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-tab-management-primary/candidate-v5/soda', '--isolated']' returned non-zero exit status 1.
```

## 既存の固定タブ入力の再現と修正

Rust main `6cddc977` と TUI source hash が一致する保存済み正例バイナリでも、同じ navigation fixture の同じ箇所が失敗した（baseline 1 回、候補 1 回）。切り分けの再試行は増やしていない。さらにキーを一つの read に固定する単体試験を追加し、修正前に意図した assertion で失敗することを確認した。未対応 MoveTab を切替境界として扱っていたため、同じバッチの通常文字まで破棄していた。

```text
warning: unused import: `STANDARD`
 --> third_party/alacritty_terminal/src/term/kitty_graphics.rs:5:69
  |
5 |     engine::general_purpose::{GeneralPurpose, GeneralPurposeConfig, STANDARD},
  |                                                                     ^^^^^^^^
  |
  = note: `#[warn(unused_imports)]` (part of `#[warn(unused)]`) on by default

warning: `alacritty_terminal` (lib) generated 1 warning (run `cargo fix --lib -p alacritty_terminal` to apply 1 suggestion)
   Compiling sodashitsu-tui v0.1.0 (/workspaces/sodashiitsu-rust/crates/tui)
warning: field `revision` is never read
  --> crates/tui/src/connection/machine.rs:60:9
   |
58 | pub(crate) struct MachineCatalog {
   |                   -------------- field in this struct
59 |     pub runtime_id: Uuid,
60 |     pub revision: Uuid,
   |         ^^^^^^^^
   |
   = note: `#[warn(dead_code)]` (part of `#[warn(unused)]`) on by default

warning: variant `Unchanged` is never constructed
  --> crates/tui/src/scrollback.rs:80:5
   |
79 | pub(crate) enum BrowseEffect {
   |                 ------------ variant in this enum
80 |     Unchanged,
   |     ^^^^^^^^^
   |
   = note: `BrowseEffect` has a derived impl for the trait `Debug`, but this is intentionally ignored during dead code analysis

warning: field `end` is never read
   --> crates/tui/src/scrollback.rs:109:5
    |
106 | struct Selection {
    |        --------- field in this struct
...
109 |     end: CellPos,
    |     ^^^
    |
    = note: `Selection` has derived impls for the traits `Debug` and `Clone`, but these are intentionally ignored during dead code analysis

warning: method `kind` is never used
   --> crates/tui/src/scrollback.rs:133:19
    |
132 | impl SelectionProof {
    | ------------------- method in this implementation
133 |     pub(crate) fn kind(&self) -> SelectionKind {
    |                   ^^^^

warning: `sodashitsu-tui` (lib test) generated 4 warnings
    Finished `release` profile [optimized] target(s) in 19.35s
     Running unittests src/lib.rs (target/release/build/sodashitsu-tui/a5c47deeab1c1069/out/sodashitsu_tui-a5c47deeab1c1069)

running 1 test
test view::tab::machine::ownership_tests::unsupported_tab_navigation_keeps_same_read_keys ... FAILED

failures:

---- view::tab::machine::ownership_tests::unsupported_tab_navigation_keeps_same_read_keys stdout ----

thread 'view::tab::machine::ownership_tests::unsupported_tab_navigation_keeps_same_read_keys' (721507) panicked at crates/tui/src/view/tab/machine/ownership_tests.rs:1278:9:
assertion failed: matches!(viewer.signals.input.as_mut().unwrap().take(), Some(Job::Keys(bytes))
    if bytes == b"ab")
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    view::tab::machine::ownership_tests::unsupported_tab_navigation_keeps_same_read_keys

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 227 filtered out; finished in 0.00s

error: test failed, to rerun pass `-p sodashitsu-tui --lib`
```

```text
ok old and new runs received no input while the new outer frame was physically blocked
ok relative and numeric tab selections wrapped, kept run IDs and ignored a missing index
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_tab_navigation.py", line 222, in <module>
    main(binary)
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_tab_navigation.py", line 155, in main
    fixture.until(lambda: received(folders[0]) == b"FIXED_TAB")
  File "/workspaces/sodashiitsu-rust/scripts/smoke_machine_ssh.py", line 34, in until
    assert time.monotonic() < deadline, 'private fixture deadline'
           ^^^^^^^^^^^^^^^^^^^^^^^^^^^
AssertionError: private fixture deadline
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_tab_navigation.py", line 224, in <module>
    subprocess.run(["unshare", "--user", "--map-root-user", "--mount", "--net", sys.executable,
  File "/usr/lib/python3.12/subprocess.py", line 571, in run
    raise CalledProcessError(retcode, process.args,
subprocess.CalledProcessError: Command '['unshare', '--user', '--map-root-user', '--mount', '--net', '/usr/bin/python3', '/workspaces/sodashiitsu-rust/scripts/smoke_terminal_tab_navigation.py', '/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-remote-git-verification/candidate-v2/soda', '--isolated']' returned non-zero exit status 1.
```

## 取消バッチの fixture 入力

fixture の ESC と後続 ASCII を一括送信すると Alt キー列として解釈されるため、同一 read の取消を確認する入力には Ctrl+C を使用する。ESC 単独の取消は既存 decoder 試験で確認している。以下の原出力は誤った fixture 入力による失敗。

```text
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_tab_management.py", line 600, in <module>
    main(binary, log)
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_tab_management.py", line 585, in main
    run_case(soda, root / 'default', log / 'default', False)
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_tab_management.py", line 211, in run_case
    normal(tty, child_pane, '操舵室二', log, 'rename-cancelled', after=offset)
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_tab_management.py", line 69, in normal
    return frame(tty, 'input ' + pane[:8], log, name, after=after, predicate=matches)
           ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_tab_management.py", line 58, in frame
    assert remaining > 0, f'{name}: {text!r} absent from completed screen: {current["lines"]!r}'
           ^^^^^^^^^^^^^
AssertionError: rename-cancelled: 'input 72d994a7' absent from completed screen: ['Rename tab', '操舵室二 / 802abae9', 'Enter: rename / Esc: cancel / Ctrl+U: clear', 'CANCELLED_NAMEHOST_CANCEL', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '']
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_tab_management.py", line 602, in <module>
    subprocess.run(['unshare', '--user', '--map-root-user', '--mount', '--propagation', 'private',
  File "/usr/lib/python3.12/subprocess.py", line 571, in run
    raise CalledProcessError(retcode, process.args,
subprocess.CalledProcessError: Command '['unshare', '--user', '--map-root-user', '--mount', '--propagation', 'private', '--pid', '--fork', '--kill-child', '--mount-proc', '--net', '/usr/bin/python3', '/workspaces/sodashiitsu-rust/scripts/smoke_terminal_tab_management.py', '/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-tab-management-primary/candidate-v5/soda', '--isolated']' returned non-zero exit status 1.
```

## 最終候補の受け入れ基準との対応

| AC | 判定と根拠 |
| --- | --- |
| AC1 | pass。通常/絶対 state dir の追加、別 UUID と実子 PTY の応答。 |
| AC2 | pass。2 回の UTF-8 改名、現在見出し、別シナリオの通常再起動で同一 UUID と保存名。 |
| AC3 | pass。y 確認で対象 tab 消失、子 PID 消滅、元の同一 pane/run の fresh 入力。 |
| AC4 | pass。改名/終了取消、Enter と paste y の非確定、保存構成不変。古い digest/run/全 pane 集合拒否は private bridge 試験、対象消失時の未確認入力遮断は既存実 TTY 回帰で確認。 |
| AC5 | pass。実 shell 不在の起動拒否、適用済み 200 応答の喪失時に結果不明を表示し POST 1 回・tab 2 個・元 run 入力・子への手動移動を確認。適用中 grant 失効は保存/応答の server 試験。 |
| AC6 | pass。既存移動・ズーム・分割 16 経路、固定/SSH の三操作拒否と要求なし、A/B 構成不変。 |
| AC-I1 | pass。改名欄・終了確認の完成画面と対象、未確定名の取消。 |
| AC-I2 | pass。Enter 改名、単独 y 終了、Enter/paste の非確定、n/Ctrl+C 取消。ESC は decoder 試験も照合。 |
| AC-I3 | pass。実外側 TTY のキーだけで子と元の PTY の応答まで通す。 |
| AC-I4 | pass。private tap の ACK と実 PTY fresh fence、接続の実 snapshot の focus/run 照合、描画と ACK の前後の既存所有試験。 |
| AC-I5 | pass。同 read の GHOST_ADD / GHOST_CANCEL が両 PTY に入らないこと、貼付による誤確定なし、固定/遠隔の未対応移動後の通常文字維持。 |

## 最終候補の実 TTY 原出力

```text
ok default: add, rename twice, cancel, close and same-run return
READY initial pane_ack request {'pane_id': 'e7948ca3-a156-48bd-9e91-9c507853daa9', 'run_id': '5ae4fcfa-2e72-4c5f-a7f7-6d4aeffcb73c', 'sequence': '1'}
READY raw PTY fence received GIT_READY_3156883b208a4d218ee5c1c2a13b05ff baseline bytes 42
ok explicit: add, rename twice, cancel, close and same-run return
READY initial pane_ack request {'pane_id': '17e80fca-50f1-469a-a9a5-9e9fd43efd53', 'run_id': 'd93fecad-e2df-4e36-8a45-268be073f67c', 'sequence': '1'}
READY raw PTY fence received GIT_READY_6a0eda7dd85e47b0a6822ce90c11314c baseline bytes 42
ok lost-add-reply: applied once, reported unknown, and child remained selectable
READY initial pane_ack request {'pane_id': '0caad806-ea7f-480a-ada8-cf3946fd0ee0', 'run_id': '7810f12b-46b7-4424-a1fb-77550442bbda', 'sequence': '1'}
READY raw PTY fence received GIT_READY_01da31a2ed24419c80930fcfa1856810 baseline bytes 42
ok spawn-rejection: add rejected and original run remained usable
ok persistence: saved tab UUID and name after a separate server restart
ok last-tab: normal exit without recreating a workspace
ok stopped tab: rename saved without starting its pane
ok fixed tab: management refused without a request
ok remote: tab management refused without a remote request
```

## 既存機能の最終候補での回帰

```text
ok old and new runs received no input while the new outer frame was physically blocked
ok relative and numeric tab selections wrapped, kept run IDs and ignored a missing index
ok a later default TUI opened the saved tab and explicit tabs kept their scope
ok the normal TUI navigated from a stopped tab without forwarding its keys
ok deleting a target during the blocked switch restored the outer terminal without input
ok server shutdown during a blocked switch revoked the view and preserved the outer terminal
```

```text
ok zoom painted only the selected pane and discarded keys and paste before its first ACK
ok unzoom restored both panes, retained the selected run and preserved both original PTYs
ok explicitly selected pane and tab ignored the zoom chord and kept ordinary input
ok removing the selected pane while zoom was drawing restored the TTY and preserved the sibling
ok server shutdown during the replacement draw restored the TTY without retrying zoom or input
```

```text
ok right split acquired a new run in the saved directory after real redraw and ACK
ok down split restored the complete layout from zoom and selected only the new PTY
ok fixed pane and tab kept their scope when split chords were pressed
ok missing saved directory gave no new pane or input and restored the real TTY
ok removing the new split during redraw delivered no input and retained all earlier runs
```

## 固定・遠隔の未対応タブ移動の負対照

```text
$ /home/asaomaro/.cargo/bin/cargo test --release --locked -p sodashitsu-tui --lib unsupported_tab_navigation_keeps_same_read_keys -- --test-threads=1
running 1 test
test view::tab::machine::ownership_tests::unsupported_tab_navigation_keeps_same_read_keys ... FAILED

failures:

---- view::tab::machine::ownership_tests::unsupported_tab_navigation_keeps_same_read_keys stdout ----

thread 'view::tab::machine::ownership_tests::unsupported_tab_navigation_keeps_same_read_keys' (725500) panicked at crates/tui/src/view/tab/machine/ownership_tests.rs:1278:9:
assertion failed: matches!(viewer.signals.input.as_mut().unwrap().take(), Some(Job::Keys(bytes))
    if bytes == b"ab")
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    view::tab::machine::ownership_tests::unsupported_tab_navigation_keeps_same_read_keys

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 227 filtered out; finished in 0.00s

error: test failed, to rerun pass `-p sodashitsu-tui --lib`
```

```json
{
  "argv": [
    "/home/asaomaro/.cargo/bin/cargo",
    "test",
    "--release",
    "--locked",
    "-p",
    "sodashitsu-tui",
    "--lib",
    "unsupported_tab_navigation_keeps_same_read_keys",
    "--",
    "--test-threads=1"
  ],
  "negative_exit": 101,
  "cmp_exit": 0,
  "sha256": "fd6643d653bd6972daff0606332823349e66adf150307372b1d1d51739472f6e",
  "backup_sha256": "fd6643d653bd6972daff0606332823349e66adf150307372b1d1d51739472f6e",
  "mode": "0o644",
  "backup_mode": "0o644",
  "positive_argv": [
    "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-tab-management-primary/positive-v11/tui-tests",
    "unsupported_tab_navigation_keeps_same_read_keys",
    "--test-threads=1"
  ],
  "positive_exit": 0
}
```

```text

running 1 test
test view::tab::machine::ownership_tests::unsupported_tab_navigation_keeps_same_read_keys ... ok

test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 227 filtered out; finished in 0.00s

```

## 最終レビュー R1 の記録修正後の検証

verification.json の起動確認を passed へ同期し、walkthrough.md を実際の成功記録へ更新した。JSON の再読込み、終了コード0、候補バイナリ SHA、凍結25ファイルの SHA と reruns_counted=false を照合して合格。製品・fixture・候補は不変のため、133 unique の実行結果と正式 smoke を再利用し、全体テストや同じ9経路を再実行・再加算しない。
