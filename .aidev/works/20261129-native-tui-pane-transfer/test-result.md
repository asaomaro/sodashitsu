# テスト結果：通常TUIで既存のペインを別のタブへ移す

coding/T1完了。固定v12の関連50件と3件の実負対照は合格、復元後の同じ正例もpass。TUIと実TTYを含むwork全体の受入は未完了。

## 中間版で実行したもの（履歴）

- 既存release targetでdomain/protocol/serverの中間型検査一回、serverの中間型検査二回がexit 0。各回fmt後のRust/Cargo全1221入力を固定し、検査終了後もSHA一致を確認した。[実コマンド・結果](evidence/t1-preparation-checks.json)
- v6固定binaryでdomainのoperations全11件、protocol/jsonのlocal_tui関連8件がpass（失敗0、ignored0）。protocolの他149件はfilter対象外。初期準備版の結果であり、サーバー動作・負対照・TUI・最終受入はこれから実施する。[テストの固定記録](evidence/t1-preparation-tests.json)
- serverの全test targetのrelease型検査もexit 0。リンク／実行を表さず、テスト件数に含めない。

## 受け入れ基準ごとの判定

- AC1〜AC9: T1のドメイン／サーバー部分を固定v12で検証。TUIと実TTYを含む総合判定はT2/T3待ち。
- AC-I1〜AC-I5: TUI／実TTYは未検証。

## 失敗の証跡

初回HTTP／Hub結線の中間型検査（t1-wire-check-v4）で型推論の不足を検出。修正前の実診断を以下に記録する。

```text
$ /home/asaomaro/.cargo/bin/cargo check --release --locked -p sodashitsu-server --message-format=json
error[E0282]: type annotations needed for `&(_, _, _, _)`
   --> crates/server/src/runtime/panes/graph_worktrees.rs:183:49
    |
183 |                     reading.as_ref().is_ok_and(|(_, directory, source, _)| {
    |                                                 ^^^^^^^^^^^^^^^^^^^^^^^^^
184 |                         target.directory(context.deadline()) == (directory.clone(), *source)
    |                                                                  --------- type must be known at this point
    |
help: consider giving this closure parameter an explicit type, where the placeholders `_` are specified
    |
183 |                     reading.as_ref().is_ok_and(|(_, directory, source, _): &(_, _, _, _)| {
    |                                                                          +++++++++++++++

exit: 101
```

## 起動確認（smoke）

未実施。T3コミット後、test工程で固定候補の外部worktree正式起動を行う。

## 未検証の穴（skip / 環境不足）

実装途中のため、このworkの受け入れは未実施。検証範囲はLinuxローカル通常TUIで、固定／実SSHでは移動の拒否と通常入力を確認する。

### domain単独のtest build（v5）

serverの `--tests` 型検査はexit 0（96.17秒）。domainの単独test buildでは、テストが未有効のuuid/v4に依存していた。依存featureは足さず、既存のdomainのUUID発行関数を使う。

```text
$ /home/asaomaro/.cargo/bin/cargo test --release --locked -p sodashitsu-domain --test operations --no-run --message-format=json
error[E0599]: no associated function or constant named `new_v4` found for struct `Uuid` in the current scope
   --> crates/domain/tests/operations.rs:674:25
    |
674 |     let new_tab = Uuid::new_v4();
    |                         ^^^^^^ associated function or constant not found in `Uuid`
    |
note: if you're trying to build a new `Uuid` consider using one of the following associated functions:
      uuid::builder::<impl Uuid>::nil
      uuid::builder::<impl Uuid>::max
      uuid::builder::<impl Uuid>::from_fields
      uuid::builder::<impl Uuid>::from_fields_le
      and 10 others
   --> /home/asaomaro/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f/uuid-1.29.2/src/builder.rs:72:5
    |
 72 |     pub const fn nil() -> Self {
    |     ^^^^^^^^^^^^^^^^^^^^^^^^^^
...
 98 |     pub const fn max() -> Self {
    |     ^^^^^^^^^^^^^^^^^^^^^^^^^^
...
122 |     pub const fn from_fields(d1: u32, d2: u16, d3: u16, d4: &[u8; 8]) -> Uuid {
    |     ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
...
168 |     pub const fn from_fields_le(d1: u32, d2: u16, d3: u16, d4: &[u8; 8]) -> Uuid {
    |     ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^

error[E0599]: no associated function or constant named `new_v4` found for struct `Uuid` in the current scope
   --> crates/domain/tests/operations.rs:704:26
    |
704 |     let split_id = Uuid::new_v4();
    |                          ^^^^^^ associated function or constant not found in `Uuid`
    |
note: if you're trying to build a new `Uuid` consider using one of the following associated functions:
      uuid::builder::<impl Uuid>::nil
      uuid::builder::<impl Uuid>::max
      uuid::builder::<impl Uuid>::from_fields
      uuid::builder::<impl Uuid>::from_fields_le
      and 10 others
   --> /home/asaomaro/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f/uuid-1.29.2/src/builder.rs:72:5
    |
 72 |     pub const fn nil() -> Self {
    |     ^^^^^^^^^^^^^^^^^^^^^^^^^^
...
 98 |     pub const fn max() -> Self {
    |     ^^^^^^^^^^^^^^^^^^^^^^^^^^
...
122 |     pub const fn from_fields(d1: u32, d2: u16, d3: u16, d4: &[u8; 8]) -> Uuid {
    |     ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
...
168 |     pub const fn from_fields_le(d1: u32, d2: u16, d3: u16, d4: &[u8; 8]) -> Uuid {
    |     ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^

exit: 101
```

### サーバーv7の実HTTP契約試験

サーバーbinaryはrelease build exit 0（307.16秒）後にコピー固定。actor三件とGit／worktree／通知／graph各一件はpass。HTTP契約一件が拒否コードの欠落でfail。rootの一次読解では `http.rs::admit` がエラー応答をsanitizeし、新handlerに既存の型付きエラー保持用extension／sanitizeの接続が無いことを確認。修正前の実出力を残す。

```text
$ unshare --user --map-root-user --mount --propagation private --pid --fork --kill-child --mount-proc --net /bin/sh /workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/pane-transfer-primary/isolated-test.sh /workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/pane-transfer-primary/positive-server-preparation-v7/server-tests runtime::bridge::local_tui::tests::pane_transfer:: --test-threads=1

running 1 test
test runtime::bridge::local_tui::tests::pane_transfer::private_transfer_new_tab_preserves_runs_and_rejects_stale_plan ... FAILED

failures:

---- runtime::bridge::local_tui::tests::pane_transfer::private_transfer_new_tab_preserves_runs_and_rejects_stale_plan stdout ----

thread 'runtime::bridge::local_tui::tests::pane_transfer::private_transfer_new_tab_preserves_runs_and_rejects_stale_plan' (3) panicked at crates/server/src/runtime/bridge/local_tui/tests/pane_transfer.rs:93:5:
assertion `left == right` failed
  left: Null
 right: "unauthorized"
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    runtime::bridge::local_tui::tests::pane_transfer::private_transfer_new_tab_preserves_runs_and_rejects_stale_plan

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 1470 filtered out; finished in 0.04s

exit: 101
```

### server v8 test build

remote経路のHTTPステータス文字列が既存のJSON status変数を隠していた。実行前の型検査で検出し、修正前の生診断を記録する。v8の新規実fixtureはまだ実行していない。

```text
$ /home/asaomaro/.cargo/bin/cargo test --release --locked -p sodashitsu-server --lib --no-run --message-format=json
error[E0277]: the type `str` cannot be indexed by `&str`
   --> crates/server/src/runtime/bridge/local_tui/tests/pane_transfer.rs:145:47
    |
145 |     assert_eq!(status_after["run_id"], status["run_id"]);
    |                                               ^^^^^^^^ string indices are ranges of `usize`
    |
    = help: the trait `SliceIndex<str>` is not implemented for `&str`
    = note: required for `std::string::String` to implement `std::ops::Index<&str>`

exit: 101
```

### server v10 動作検証

13群の関連試験は30 passed / 1 failed / 0 ignored。修正済みHTTPの4件、実approval・旧binding/operator、Git/PTY cwd、遅いSettled、completion flightと関連回帰がpass。完了通知複合試験のmode4は未置換後のglobal faultによる旧notice退役を切替処理と混同するassertionで失敗した。生出力を修正前に記録する。[全実行記録](evidence/t1-v10-tests.json)

```text
$ timeout 90s unshare --user --map-root-user --mount --propagation private --pid --fork --kill-child --mount-proc --net /bin/sh /workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/pane-transfer-primary/isolated-test.sh /workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/pane-transfer-primary/positive-server-t1-v10/server-tests notification_reply_rejects_changed_screen_before_first_byte --test-threads=1

running 1 test
test runtime::panes::hub::prompt_input::scheduled::tests::notification_reply_rejects_changed_screen_before_first_byte ... FAILED

failures:

---- runtime::panes::hub::prompt_input::scheduled::tests::notification_reply_rejects_changed_screen_before_first_byte stdout ----

thread 'runtime::panes::hub::prompt_input::scheduled::tests::notification_reply_rejects_changed_screen_before_first_byte' (3) panicked at crates/server/src/runtime/panes/prompt_input/scheduled_tests.rs:371:17:
assertion failed: old_notice.current().is_some()
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    runtime::panes::hub::prompt_input::scheduled::tests::notification_reply_rejects_changed_screen_before_first_byte

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 1475 filtered out; finished in 6.97s

exit: 101
```

### server v11 通知fixtureの待機解除

v11 buildはexit 0（221.71秒）。保存結果後・fault前の新しい停止点での観測とSource/Fault分岐は通過したが、global faultで既にキャンセルされた待機のrelease senderを成功前提でunwrapしていた。故障時のキャンセルは許容し、以後も実PTY無入力を確認する。修正前の生出力を記録する。

```text
$ timeout 90s unshare --user --map-root-user --mount --propagation private --pid --fork --kill-child --mount-proc --net /bin/sh /workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/pane-transfer-primary/isolated-test.sh /workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/pane-transfer-primary/positive-server-t1-v11/server-tests notification_reply_rejects_changed_screen_before_first_byte --test-threads=1

running 1 test
test runtime::panes::hub::prompt_input::scheduled::tests::notification_reply_rejects_changed_screen_before_first_byte ... FAILED

failures:

---- runtime::panes::hub::prompt_input::scheduled::tests::notification_reply_rejects_changed_screen_before_first_byte stdout ----

thread 'runtime::panes::hub::prompt_input::scheduled::tests::notification_reply_rejects_changed_screen_before_first_byte' (3) panicked at crates/server/src/runtime/panes/prompt_input/scheduled_tests.rs:394:22:
called `Result::unwrap()` on an `Err` value: ()
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    runtime::panes::hub::prompt_input::scheduled::tests::notification_reply_rejects_changed_screen_before_first_byte

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 1475 filtered out; finished in 7.03s

exit: 101
```

## T1 固定v12の最終正例

serverの関連31件、domainのoperations11件、protocol/jsonのlocal_tui8件、計50件がpass（失敗0、ignored0）。protocolの他149件などfilter対象外は合格数に含めない。Rust/Cargo全1224入力を同一manifestへ固定し、コピー時のSHA一致を確認した3種類のbinaryを使った。[実行と固定の記録](evidence/t1-positive-v12.json)。TUIと実TTYの最終受入は後続T2/T3であり、ここでは未受入。

## 実負対照

### 内部Editの公開JSON拒否

`MoveTerminalPane`だけのskip_deserializingを外して実バイナリを再ビルド（exit0）。狙った公開JSON拒否assertionがexit101で失敗。cmp／SHA／modeと全1224入力を復元し、同じ固定正例がexit0で通ることを確認。[変異](evidence/negative-move-private-v12-mutation.patch)・[復元と実行の記録](evidence/negative-move-private-v12-receipt.json)。

```text
$ /workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/pane-transfer-primary/negative-move-private-v12/mutant-tests transfer_inserts_right_and_preserves_remaining_layout --exact --test-threads=1

running 1 test
test transfer_inserts_right_and_preserves_remaining_layout ... FAILED

failures:

---- transfer_inserts_right_and_preserves_remaining_layout stdout ----

thread 'transfer_inserts_right_and_preserves_remaining_layout' (1673974) panicked at crates/domain/tests/operations.rs:745:5:
assertion failed: serde_json::from_str::<Edit>(&format!(r#"{{"op":"move_terminal_pane","source":"{pane}","workspace_id":"{wid}","tab_id":null,"reserved_id":"{split_id}"}}"#)).is_err()
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    transfer_inserts_right_and_preserves_remaining_layout

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 10 filtered out; finished in 0.00s

exit: 101
```

### 移動前の通知返信権限の失効

旧reply gateを閉じる処理だけを外した実ビルドはexit0、旧返信権限の拒否assertionはexit101。ソースのcmp／SHA／modeと全1224入力の復元、同じ固定正例のexit0を確認した。[変異](evidence/negative-notice-reply-v12-mutation.patch)・[実行と復元](evidence/negative-notice-reply-v12-receipt.json)。

```text
$ timeout 90s unshare --user --map-root-user --mount --propagation private --pid --fork --kill-child --mount-proc --net /bin/sh /workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/pane-transfer-primary/isolated-test.sh /workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/pane-transfer-primary/negative-notice-reply-v12/mutant-tests runtime::panes::notifications::waiting_occurrence_tests::transfer_reprojects_only_unconsumed_waiting_and_revokes_old_gates --exact --test-threads=1

running 1 test
test runtime::panes::notifications::waiting_occurrence_tests::transfer_reprojects_only_unconsumed_waiting_and_revokes_old_gates ... FAILED

failures:

---- runtime::panes::notifications::waiting_occurrence_tests::transfer_reprojects_only_unconsumed_waiting_and_revokes_old_gates stdout ----

thread 'runtime::panes::notifications::waiting_occurrence_tests::transfer_reprojects_only_unconsumed_waiting_and_revokes_old_gates' (3) panicked at crates/server/src/runtime/panes/notifications.rs:1554:9:
assertion failed: attempt.while_open(|| ()).is_none()
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    runtime::panes::notifications::waiting_occurrence_tests::transfer_reprojects_only_unconsumed_waiting_and_revokes_old_gates

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 1475 filtered out; finished in 0.00s


exit: 101
```

### 旧所属で採ったグラフ観測の拒否

現在のTarget所属を検査する条件だけを外した実ビルドはexit0、旧所属の遅いSettledを拒否するassertionはexit101。ソースのcmp／SHA／modeと全1224入力の復元、同じ固定正例のexit0を確認した。[変異](evidence/negative-graph-current-v12-mutation.patch)・[実行と復元](evidence/negative-graph-current-v12-receipt.json)。

```text
$ timeout 90s unshare --user --map-root-user --mount --propagation private --pid --fork --kill-child --mount-proc --net /bin/sh /workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/pane-transfer-primary/isolated-test.sh /workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/pane-transfer-primary/negative-graph-current-v12/mutant-tests runtime::panes::graph_delivery::tests::stale_settled_sample_cannot_clear_new_membership_observation --exact --test-threads=1

running 1 test
test runtime::panes::graph_delivery::tests::stale_settled_sample_cannot_clear_new_membership_observation ... FAILED

failures:

---- runtime::panes::graph_delivery::tests::stale_settled_sample_cannot_clear_new_membership_observation stdout ----

thread 'runtime::panes::graph_delivery::tests::stale_settled_sample_cannot_clear_new_membership_observation' (3) panicked at crates/server/src/runtime/panes/graph_delivery.rs:1053:9:
assertion failed: !delivery.observe_settled(&owners, &old_target, None, now)
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    runtime::panes::graph_delivery::tests::stale_settled_sample_cannot_clear_new_membership_observation

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 1475 filtered out; finished in 0.05s


exit: 101
```

## T1完了時の判定

固定入力1224件と正例binaryの一致を保ち、server31／domain11／protocol8の計50件、実ビルドによる3件の負対照と各復元後の同一正例を確認した。最後の `cargo fmt -- --check` と `git diff --check` はexit0。独立タスク点検T1は2ラウンドとも指摘0。D15の最終fixture差分はcrossと独立最終レビューで確認する。T2/T3と正式smoke、全体受入は未完了。
