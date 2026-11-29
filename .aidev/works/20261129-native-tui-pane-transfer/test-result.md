# テスト結果：通常TUIで既存のペインを別のタブへ移す

coding/T1〜T3完了。固定バイナリでRust関連316件（T1:50、TUI:266）、実TTY移動20シナリオと既存経路8件がpass。計344件、最終結果の失敗0・skip0。正式なコミット済み外部worktreeスモーク20シナリオもpass。独立最終レビューも指摘0件で通過。過去の失敗と修正前の生出力は以下に保持する。

## 中間版で実行したもの（履歴）

- 既存release targetでdomain/protocol/serverの中間型検査一回、serverの中間型検査二回がexit 0。各回fmt後のRust/Cargo全1221入力を固定し、検査終了後もSHA一致を確認した。[実コマンド・結果](evidence/t1-preparation-checks.json)
- v6固定binaryでdomainのoperations全11件、protocol/jsonのlocal_tui関連8件がpass（失敗0、ignored0）。protocolの他149件はfilter対象外。初期準備版の結果であり、サーバー動作・負対照・TUI・最終受入はこれから実施する。[テストの固定記録](evidence/t1-preparation-tests.json)
- serverの全test targetのrelease型検査もexit 0。リンク／実行を表さず、テスト件数に含めない。

## 受け入れ基準ごとの判定（T1中間時点の履歴）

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

T3のコミットb1607f0eを別worktreeで起動し、固定製品と全入力一致で正式smokeを通過した。詳細と全生出力は末尾の正式起動確認を参照。

## 未検証の穴（skip / 環境不足）

T1中間時点では実装途中で、workの受入は未実施だった。検証範囲はLinuxローカル通常TUIで、固定／実SSHでは移動の拒否と通常入力を確認する。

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

## T2 共有復帰処理の抽出時の型検査

最初のrelease型検査で、既存ownership試験の旧フィールド名・型参照11箇所を検出（exit101）。製品・試験の一括改名が必要。修正前の実診断:

```text
$ /home/asaomaro/.cargo/bin/cargo check --release --locked -p sodashitsu-tui --tests --message-format=json
error[E0433]: cannot find `Pending` in `pane_arrangement`
   --> crates/tui/src/view/tab/machine/ownership_tests.rs:571:62
    |
571 |     viewer.pane_arrangement_pending = Some(pane_arrangement::Pending::Editing);
    |                                                              ^^^^^^^ could not find `Pending` in `pane_arrangement`
    |
note: these structs exist but are inaccessible
   --> crates/tui/src/connection/tab.rs:300:1
    |
300 | struct Pending {
    | ^^^^^^^^^^^^^^ `crate::connection::tab::Pending`: not accessible
    |
   ::: crates/tui/src/connection/tab/questions.rs:73:1
    |
 73 | struct Pending {
    | ^^^^^^^^^^^^^^ `crate::connection::tab::questions::Pending`: not accessible
    |
   ::: crates/tui/src/projection.rs:439:1
    |
439 | struct Pending {
    | ^^^^^^^^^^^^^^ `crate::projection::Pending`: not accessible
help: consider importing one of these items
    |
  1 + use crate::view::tab::layout_restore::Pending;
    |
  1 + use crate::view::tab::pane_management::Pending;
    |
  1 + use std::future::Pending;
    |
help: if you import `Pending`, refer to it directly
    |
571 -     viewer.pane_arrangement_pending = Some(pane_arrangement::Pending::Editing);
571 +     viewer.pane_arrangement_pending = Some(Pending::Editing);
    |

error[E0433]: cannot find `Pending` in `pane_arrangement`
   --> crates/tui/src/view/tab/machine/ownership_tests.rs:596:62
    |
596 |     viewer.pane_arrangement_pending = Some(pane_arrangement::Pending::Editing);
    |                                                              ^^^^^^^ could not find `Pending` in `pane_arrangement`
    |
note: these structs exist but are inaccessible
   --> crates/tui/src/connection/tab.rs:300:1
    |
300 | struct Pending {
    | ^^^^^^^^^^^^^^ `crate::connection::tab::Pending`: not accessible
    |
   ::: crates/tui/src/connection/tab/questions.rs:73:1
    |
 73 | struct Pending {
    | ^^^^^^^^^^^^^^ `crate::connection::tab::questions::Pending`: not accessible
    |
   ::: crates/tui/src/projection.rs:439:1
    |
439 | struct Pending {
    | ^^^^^^^^^^^^^^ `crate::projection::Pending`: not accessible
help: consider importing one of these items
    |
  1 + use crate::view::tab::layout_restore::Pending;
    |
  1 + use crate::view::tab::pane_management::Pending;
    |
  1 + use std::future::Pending;
    |
help: if you import `Pending`, refer to it directly
    |
596 -     viewer.pane_arrangement_pending = Some(pane_arrangement::Pending::Editing);
596 +     viewer.pane_arrangement_pending = Some(Pending::Editing);
    |

error[E0433]: cannot find `Pending` in `pane_arrangement`
   --> crates/tui/src/view/tab/machine/ownership_tests.rs:715:62
    |
715 |     viewer.pane_arrangement_pending = Some(pane_arrangement::Pending::Editing);
    |                                                              ^^^^^^^ could not find `Pending` in `pane_arrangement`
    |
note: these structs exist but are inaccessible
   --> crates/tui/src/connection/tab.rs:300:1
    |
300 | struct Pending {
    | ^^^^^^^^^^^^^^ `crate::connection::tab::Pending`: not accessible
    |
   ::: crates/tui/src/connection/tab/questions.rs:73:1
    |
 73 | struct Pending {
    | ^^^^^^^^^^^^^^ `crate::connection::tab::questions::Pending`: not accessible
    |
   ::: crates/tui/src/projection.rs:439:1
    |
439 | struct Pending {
    | ^^^^^^^^^^^^^^ `crate::projection::Pending`: not accessible
help: consider importing one of these items
    |
  1 + use crate::view::tab::layout_restore::Pending;
    |
  1 + use crate::view::tab::pane_management::Pending;
    |
  1 + use std::future::Pending;
    |
help: if you import `Pending`, refer to it directly
    |
715 -     viewer.pane_arrangement_pending = Some(pane_arrangement::Pending::Editing);
715 +     viewer.pane_arrangement_pending = Some(Pending::Editing);
    |

error[E0433]: cannot find `Pending` in `pane_arrangement`
   --> crates/tui/src/view/tab/machine/ownership_tests.rs:738:62
    |
738 |     viewer.pane_arrangement_pending = Some(pane_arrangement::Pending::Awaiting {
    |                                                              ^^^^^^^ could not find `Pending` in `pane_arrangement`
    |
note: these structs exist but are inaccessible
   --> crates/tui/src/connection/tab.rs:300:1
    |
300 | struct Pending {
    | ^^^^^^^^^^^^^^ `crate::connection::tab::Pending`: not accessible
    |
   ::: crates/tui/src/connection/tab/questions.rs:73:1
    |
 73 | struct Pending {
    | ^^^^^^^^^^^^^^ `crate::connection::tab::questions::Pending`: not accessible
    |
   ::: crates/tui/src/projection.rs:439:1
    |
439 | struct Pending {
    | ^^^^^^^^^^^^^^ `crate::projection::Pending`: not accessible
help: consider importing one of these items
    |
  1 + use crate::view::tab::layout_restore::Pending;
    |
  1 + use crate::view::tab::pane_management::Pending;
    |
  1 + use std::future::Pending;
    |
help: if you import `Pending`, refer to it directly
    |
738 -     viewer.pane_arrangement_pending = Some(pane_arrangement::Pending::Awaiting {
738 +     viewer.pane_arrangement_pending = Some(Pending::Awaiting {
    |

error[E0433]: cannot find type `Pending` in this scope
   --> crates/tui/src/view/tab/pane_arrangement.rs:483:36
    |
483 |         self.layout_pending = Some(Pending::Editing);
    |                                    ^^^^^^^ use of undeclared type `Pending`
    |
note: these structs exist but are inaccessible
   --> crates/tui/src/connection/tab.rs:300:1
    |
300 | struct Pending {
    | ^^^^^^^^^^^^^^ `crate::connection::tab::Pending`: not accessible
    |
   ::: crates/tui/src/connection/tab/questions.rs:73:1
    |
 73 | struct Pending {
    | ^^^^^^^^^^^^^^ `crate::connection::tab::questions::Pending`: not accessible
    |
   ::: crates/tui/src/projection.rs:439:1
    |
439 | struct Pending {
    | ^^^^^^^^^^^^^^ `crate::projection::Pending`: not accessible
help: consider importing one of these items
    |
  2 + use crate::view::tab::layout_restore::Pending;
    |
  2 + use crate::view::tab::pane_management::Pending;
    |
  2 + use std::future::Pending;
    |

error[E0609]: no field `pane_arrangement_pending` on type `view::tab::Viewer<'_>`
   --> crates/tui/src/view/tab/machine/ownership_tests.rs:571:12
    |
571 |     viewer.pane_arrangement_pending = Some(pane_arrangement::Pending::Editing);
    |            ^^^^^^^^^^^^^^^^^^^^^^^^ unknown field
    |
help: a field with a similar name exists
    |
571 -     viewer.pane_arrangement_pending = Some(pane_arrangement::Pending::Editing);
571 +     viewer.pane_management_pending = Some(pane_arrangement::Pending::Editing);
    |

error[E0609]: no field `pane_arrangement_pending` on type `view::tab::Viewer<'_>`
   --> crates/tui/src/view/tab/machine/ownership_tests.rs:596:12
    |
596 |     viewer.pane_arrangement_pending = Some(pane_arrangement::Pending::Editing);
    |            ^^^^^^^^^^^^^^^^^^^^^^^^ unknown field
    |
help: a field with a similar name exists
    |
596 -     viewer.pane_arrangement_pending = Some(pane_arrangement::Pending::Editing);
596 +     viewer.pane_management_pending = Some(pane_arrangement::Pending::Editing);
    |

error[E0609]: no field `pane_arrangement_pending` on type `view::tab::Viewer<'_>`
   --> crates/tui/src/view/tab/machine/ownership_tests.rs:637:12
    |
637 |     viewer.pane_arrangement_pending = None;
    |            ^^^^^^^^^^^^^^^^^^^^^^^^ unknown field
    |
help: a field with a similar name exists
    |
637 -     viewer.pane_arrangement_pending = None;
637 +     viewer.pane_management_pending = None;
    |

error[E0609]: no field `pane_arrangement_pending` on type `view::tab::Viewer<'_>`
   --> crates/tui/src/view/tab/machine/ownership_tests.rs:715:12
    |
715 |     viewer.pane_arrangement_pending = Some(pane_arrangement::Pending::Editing);
    |            ^^^^^^^^^^^^^^^^^^^^^^^^ unknown field
    |
help: a field with a similar name exists
    |
715 -     viewer.pane_arrangement_pending = Some(pane_arrangement::Pending::Editing);
715 +     viewer.pane_management_pending = Some(pane_arrangement::Pending::Editing);
    |

error[E0609]: no field `pane_arrangement_pending` on type `view::tab::Viewer<'_>`
   --> crates/tui/src/view/tab/machine/ownership_tests.rs:738:12
    |
738 |     viewer.pane_arrangement_pending = Some(pane_arrangement::Pending::Awaiting {
    |            ^^^^^^^^^^^^^^^^^^^^^^^^ unknown field
    |
help: a field with a similar name exists
    |
738 -     viewer.pane_arrangement_pending = Some(pane_arrangement::Pending::Awaiting {
738 +     viewer.pane_management_pending = Some(pane_arrangement::Pending::Awaiting {
    |

error[E0609]: no field `pane_arrangement_pending` on type `view::tab::Viewer<'_>`
   --> crates/tui/src/view/tab/machine/ownership_tests.rs:784:20
    |
784 |     assert!(viewer.pane_arrangement_pending.is_none());
    |                    ^^^^^^^^^^^^^^^^^^^^^^^^ unknown field
    |
help: a field with a similar name exists
    |
784 -     assert!(viewer.pane_arrangement_pending.is_none());
784 +     assert!(viewer.pane_management_pending.is_none());
    |


exit: 101
```

### T2 初期結線の型検査

release検査はexit101。共有Pendingの参照漏れ1件とVerifyへのEndpoint借用漏れ2件。修正前の実診断:

```text
$ /home/asaomaro/.cargo/bin/cargo check --release --locked -p sodashitsu-tui --tests --message-format=json
error[E0433]: cannot find type `Pending` in this scope
   --> crates/tui/src/view/tab/pane_arrangement.rs:483:36
    |
483 |         self.layout_pending = Some(Pending::Editing);
    |                                    ^^^^^^^ use of undeclared type `Pending`
    |
note: these structs exist but are inaccessible
   --> crates/tui/src/connection/tab.rs:300:1
    |
300 | struct Pending {
    | ^^^^^^^^^^^^^^ `crate::connection::tab::Pending`: not accessible
    |
   ::: crates/tui/src/connection/tab/questions.rs:73:1
    |
 73 | struct Pending {
    | ^^^^^^^^^^^^^^ `crate::connection::tab::questions::Pending`: not accessible
    |
   ::: crates/tui/src/projection.rs:439:1
    |
439 | struct Pending {
    | ^^^^^^^^^^^^^^ `crate::projection::Pending`: not accessible
help: consider importing one of these items
    |
  2 + use crate::view::tab::layout_restore::Pending;
    |
  2 + use crate::view::tab::pane_management::Pending;
    |
  2 + use std::future::Pending;
    |

error[E0308]: mismatched types
   --> crates/tui/src/view/tab/layout_restore.rs:73:40
    |
 73 |                 verified = Some(verify(endpoint, session, grant, &expected).await);
    |                                 ------ ^^^^^^^^ expected `&Endpoint`, found `Endpoint`
    |                                 |
    |                                 arguments to this function are incorrect
    |
note: function defined here
   --> crates/tui/src/view/tab/layout_restore.rs:248:10
    |
248 | async fn verify(endpoint: &crate::connection::Endpoint, session: &str, grant: Uuid, expected: &Expected) -> bool {
    |          ^^^^^^ --------------------------------------
help: consider borrowing here
    |
 73 |                 verified = Some(verify(&endpoint, session, grant, &expected).await);
    |                                        +

error[E0308]: mismatched types
   --> crates/tui/src/view/tab/layout_restore.rs:191:40
    |
191 |                 verified = Some(verify(endpoint, session, grant, &expected).await);
    |                                 ------ ^^^^^^^^ expected `&Endpoint`, found `Endpoint`
    |                                 |
    |                                 arguments to this function are incorrect
    |
note: function defined here
   --> crates/tui/src/view/tab/layout_restore.rs:248:10
    |
248 | async fn verify(endpoint: &crate::connection::Endpoint, session: &str, grant: Uuid, expected: &Expected) -> bool {
    |          ^^^^^^ --------------------------------------
help: consider borrowing here
    |
191 |                 verified = Some(verify(&endpoint, session, grant, &expected).await);
    |                                        +


exit: 101
```

### T2 v4 一覧の狭幅表示

リンク成功・全1227入力一致で固定したv4の一覧3試験中2pass／1fail。長い名前により識別子が消える実表示assertionが失敗。修正前の生出力:

```text
$ timeout 90s unshare --user --map-root-user --mount --propagation private --pid --fork --kill-child --mount-proc --net /bin/sh .git/aidev-notification-fixtures/pane-transfer-primary/isolated-test.sh .git/aidev-notification-fixtures/pane-transfer-primary/positive-tui-t2-v4/tui-tests view::tab::pane_transfer::tests:: --test-threads=1

running 3 tests
test view::tab::pane_transfer::tests::confirmation_requires_one_fresh_key_and_rejects_paste ... ok
test view::tab::pane_transfer::tests::five_rows_show_identity_before_long_names_and_cancel_survives_small_size ... FAILED
test view::tab::pane_transfer::tests::kind_transition_discards_tail_and_collision_ids_extend ... ok

failures:

---- view::tab::pane_transfer::tests::five_rows_show_identity_before_long_names_and_cancel_survives_small_size stdout ----

thread 'view::tab::pane_transfer::tests::five_rows_show_identity_before_long_names_and_cancel_survives_small_size' (4) panicked at crates/tui/src/view/tab/pane_transfer.rs:614:9:
assertion failed: frame.contains("aaaaaaaa") && frame.contains("bbbbbbbb")
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    view::tab::pane_transfer::tests::five_rows_show_identity_before_long_names_and_cancel_survives_small_size

test result: FAILED. 2 passed; 1 failed; 0 ignored; 0 measured; 262 filtered out; finished in 0.00s


exit: 101
```

## T2 固定v6の正例

TUIのlib全266件がpass（失敗0、ignored0、filter0、4.21秒）。固定入力1227件とSHA一致を確認してコピーした同一バイナリで、移動の通信・一覧・狭幅・衝突ID・取消・物理確認と、共有する旧配置／最終Verify／実描画・ACK・FrameWitnessの関連回帰を含む全体を実行した。[固定と実行](evidence/t2-positive-v6.json)。T3実TTYの総合受入は未完了。

## T2 実負対照

### 確認の単独キー条件

単独キー条件だけを外した実ビルドはexit0、後続キーを含むyの拒否assertionがexit101。cmp／SHA／modeと全1227入力を復元し、同じ固定正例をexit0で再実行した。[変異](evidence/negative-tui-fresh-confirm-v6-mutation.patch)・[実行と復元](evidence/negative-tui-fresh-confirm-v6-receipt.json)。

```text
$ timeout 90s unshare --user --map-root-user --mount --propagation private --pid --fork --kill-child --mount-proc --net /bin/sh /workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/pane-transfer-primary/isolated-test.sh /workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/pane-transfer-primary/negative-tui-fresh-confirm-v6/mutant-tests view::tab::pane_transfer::tests::confirmation_requires_one_fresh_key_and_rejects_paste --exact --test-threads=1

running 1 test
test view::tab::pane_transfer::tests::confirmation_requires_one_fresh_key_and_rejects_paste ... FAILED

failures:

---- view::tab::pane_transfer::tests::confirmation_requires_one_fresh_key_and_rejects_paste stdout ----

thread 'view::tab::pane_transfer::tests::confirmation_requires_one_fresh_key_and_rejects_paste' (3) panicked at crates/tui/src/view/tab/pane_transfer.rs:770:9:
assertion failed: matches!(editor.input(&[TabManagementKey::Key(b"y".to_vec()),
    TabManagementKey::Invalid]), Event::None)
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    view::tab::pane_transfer::tests::confirmation_requires_one_fresh_key_and_rejects_paste

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 265 filtered out; finished in 0.00s


exit: 101
```

### 最終描画と新しい入力先の証明

最終のwitness破棄とredrawだけを外した実ビルドはexit0、実Viewerが新しいFrameWitnessを発行するassertionがexit101。cmp／SHA／modeと全1227入力を復元し、同じ固定正例をexit0で再実行した。[変異](evidence/negative-tui-final-frame-v6-mutation.patch)・[実行と復元](evidence/negative-tui-final-frame-v6-receipt.json)。

```text
$ timeout 90s unshare --user --map-root-user --mount --propagation private --pid --fork --kill-child --mount-proc --net /bin/sh /workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/pane-transfer-primary/isolated-test.sh /workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/pane-transfer-primary/negative-tui-final-frame-v6/mutant-tests view::tab::machine::ownership_tests::transfer_final_verify_redraw_publishes_fresh_witness_before_resume --exact --test-threads=1

running 1 test
test view::tab::machine::ownership_tests::transfer_final_verify_redraw_publishes_fresh_witness_before_resume ... FAILED

failures:

---- view::tab::machine::ownership_tests::transfer_final_verify_redraw_publishes_fresh_witness_before_resume stdout ----

thread 'view::tab::machine::ownership_tests::transfer_final_verify_redraw_publishes_fresh_witness_before_resume' (3) panicked at crates/tui/src/view/tab/machine/ownership_tests.rs:929:5:
assertion failed: viewer.witness.as_ref().is_some_and(|w|
        w.epoch.0 > previous.0 && w.owner.target == target)
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    view::tab::machine::ownership_tests::transfer_final_verify_redraw_publishes_fresh_witness_before_resume

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 265 filtered out; finished in 0.00s


exit: 101
```

## T2完了時の判定

TUI全266件と実負対照2件が合格。ソース1227入力の復元一致、同じ固定正例の再実行、最後の `cargo fmt -- --check` と `git diff --check` はexit0。独立taskcheckは2ラウンドで3件を検出し修正済み。D16の最終小差分はcross／最終レビュー待ち。T3の実TTYと正式smoke、work全体の受入は未完了。

## T3 初期チェックポイントv1の実TTY

3経路とも移動・保存・完成VT・移動前後run/PID・fresh receiptと通常終了までは通過。再起動後、通常TUIを再接続する前にrunningを要求する試験前提で失敗した。合格として計上せず、実際に通常TUIを開いて新しいrunと入力を観測するよう直す。修正前の全生出力:

### default-same-existing

```text
$ timeout 180s unshare --user --map-root-user --mount --propagation private --pid --fork --kill-child --mount-proc --net /bin/sh /workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/pane-transfer-primary/isolated-test.sh /usr/bin/python3 /workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/pane-transfer-primary/t3-checkpoint-v1/smoke_terminal_pane_transfer.py /workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/pane-transfer-primary/candidate-v1/soda --isolated
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/pane-transfer-primary/t3-checkpoint-v1/smoke_terminal_pane_transfer.py", line 210, in <module>
    main(str(binary), log)
  File "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/pane-transfer-primary/t3-checkpoint-v1/smoke_terminal_pane_transfer.py", line 198, in main
    run(root / name, log / name)
  File "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/pane-transfer-primary/t3-checkpoint-v1/smoke_terminal_pane_transfer.py", line 180, in <lambda>
    ('default-same-existing', lambda r,l: run_case(soda,r,l,False,False,False)),
                                          ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
  File "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/pane-transfer-primary/t3-checkpoint-v1/smoke_terminal_pane_transfer.py", line 173, in run_case
    assert pane_run(url, cookie, source) != source_run
           ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_default_launch.py", line 94, in pane_run
    assert status == 200 and body["status"] == "running"
           ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
AssertionError

exit: 1
```

### absolute-same-new

```text
$ timeout 180s unshare --user --map-root-user --mount --propagation private --pid --fork --kill-child --mount-proc --net /bin/sh /workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/pane-transfer-primary/isolated-test.sh /usr/bin/python3 /workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/pane-transfer-primary/t3-checkpoint-v1/smoke_terminal_pane_transfer.py /workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/pane-transfer-primary/candidate-v1/soda --isolated
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/pane-transfer-primary/t3-checkpoint-v1/smoke_terminal_pane_transfer.py", line 210, in <module>
    main(str(binary), log)
  File "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/pane-transfer-primary/t3-checkpoint-v1/smoke_terminal_pane_transfer.py", line 198, in main
    run(root / name, log / name)
  File "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/pane-transfer-primary/t3-checkpoint-v1/smoke_terminal_pane_transfer.py", line 181, in <lambda>
    ('absolute-same-new', lambda r,l: run_case(soda,r,l,True,False,True)),
                                      ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
  File "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/pane-transfer-primary/t3-checkpoint-v1/smoke_terminal_pane_transfer.py", line 173, in run_case
    assert pane_run(url, cookie, source) != source_run
           ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_default_launch.py", line 94, in pane_run
    assert status == 200 and body["status"] == "running"
           ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
AssertionError

exit: 1
```

### absolute-cross-existing

```text
$ timeout 180s unshare --user --map-root-user --mount --propagation private --pid --fork --kill-child --mount-proc --net /bin/sh /workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/pane-transfer-primary/isolated-test.sh /usr/bin/python3 /workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/pane-transfer-primary/t3-checkpoint-v1/smoke_terminal_pane_transfer.py /workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/pane-transfer-primary/candidate-v1/soda --isolated
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/pane-transfer-primary/t3-checkpoint-v1/smoke_terminal_pane_transfer.py", line 210, in <module>
    main(str(binary), log)
  File "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/pane-transfer-primary/t3-checkpoint-v1/smoke_terminal_pane_transfer.py", line 198, in main
    run(root / name, log / name)
  File "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/pane-transfer-primary/t3-checkpoint-v1/smoke_terminal_pane_transfer.py", line 182, in <lambda>
    ('absolute-cross-existing', lambda r,l: run_case(soda,r,l,True,True,False)),
                                            ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
  File "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/pane-transfer-primary/t3-checkpoint-v1/smoke_terminal_pane_transfer.py", line 173, in run_case
    assert pane_run(url, cookie, source) != source_run
           ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_default_launch.py", line 94, in pane_run
    assert status == 200 and body["status"] == "running"
           ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
AssertionError

exit: 1
```

## T3 チェックポイントv2の追加ケース

通常4経路・gates/lostは6件pass。追加のcancel／64／siblingsはpass、small／stale／stoppedは未完了として失敗を記録する。staleはBeforeが変更済みのため安全終了しており、元画面への復帰を要求する試験前提を確認する。smallのEsc直後resize、stoppedの最終gate前に送るnavigationは物理入力／意味処理の境界を調査する。修正前の全生出力:

### small

```text
$ timeout 180s unshare --user --map-root-user --mount --propagation private --pid --fork --kill-child --mount-proc --net /bin/sh /workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/pane-transfer-primary/isolated-test.sh /usr/bin/python3 /workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/pane-transfer-primary/t3-checkpoint-v2/smoke_terminal_pane_transfer.py /workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/pane-transfer-primary/candidate-v1/soda --isolated
READY initial pane_ack request {'pane_id': 'cddd9901-f11d-478e-a234-5962e5a6a3d0', 'run_id': '167d77d3-035a-4522-99bf-0ed1eda1e523', 'sequence': '1'}
READY raw PTY fence received GIT_READY_e935d3bbcbf4405289b3c025d6c280c6 baseline bytes 42
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/pane-transfer-primary/t3-checkpoint-v2/smoke_terminal_pane_transfer.py", line 463, in <module>
    main(str(binary), log)
  File "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/pane-transfer-primary/t3-checkpoint-v2/smoke_terminal_pane_transfer.py", line 451, in main
    run(root / name, log / name)
  File "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/pane-transfer-primary/t3-checkpoint-v2/smoke_terminal_pane_transfer.py", line 431, in <lambda>
    ('small', lambda r,l: small_case(soda,r,l)),
                          ^^^^^^^^^^^^^^^^^^^^
  File "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/pane-transfer-primary/t3-checkpoint-v2/smoke_terminal_pane_transfer.py", line 340, in small_case
    normal(tty, source, log, 'return', after=offset)
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_workspace_management.py", line 17, in normal
    return frame(tty, 'input ' + pane[:8], log, name, after=after,
           ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_tab_management.py", line 58, in frame
    assert remaining > 0, f'{name}: {text!r} absent from completed screen: {current["lines"]!r}'
           ^^^^^^^^^^^^^
AssertionError: return: 'input cddd9901' absent from completed screen: ['Move pane', 'Source cddd9901 running ', 'WS f0c411df ', '8077ffe9 ', 'Close tab:true WS:false', 'y: confirm / Esc: cancel', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '']

exit: 1
```

### stale

```text
$ timeout 180s unshare --user --map-root-user --mount --propagation private --pid --fork --kill-child --mount-proc --net /bin/sh /workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/pane-transfer-primary/isolated-test.sh /usr/bin/python3 /workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/pane-transfer-primary/t3-checkpoint-v2/smoke_terminal_pane_transfer.py /workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/pane-transfer-primary/candidate-v1/soda --isolated
READY initial pane_ack request {'pane_id': 'da41988d-62fa-4cf7-81ac-a99c7a6f2397', 'run_id': '7636d10c-40e4-4279-a126-87c77a15f843', 'sequence': '1'}
READY raw PTY fence received GIT_READY_8c054c49f28a46b5a0f278f9ef10ed03 baseline bytes 42
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/pane-transfer-primary/t3-checkpoint-v2/smoke_terminal_pane_transfer.py", line 463, in <module>
    main(str(binary), log)
  File "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/pane-transfer-primary/t3-checkpoint-v2/smoke_terminal_pane_transfer.py", line 451, in main
    run(root / name, log / name)
  File "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/pane-transfer-primary/t3-checkpoint-v2/smoke_terminal_pane_transfer.py", line 434, in <lambda>
    ('stale', lambda r,l: stale_case(soda,r,l)),
                          ^^^^^^^^^^^^^^^^^^^^
  File "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/pane-transfer-primary/t3-checkpoint-v2/smoke_terminal_pane_transfer.py", line 260, in stale_case
    normal(tty, source, log, 'return', after=offset)
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_workspace_management.py", line 17, in normal
    return frame(tty, 'input ' + pane[:8], log, name, after=after,
           ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_tab_management.py", line 58, in frame
    assert remaining > 0, f'{name}: {text!r} absent from completed screen: {current["lines"]!r}'
           ^^^^^^^^^^^^^
AssertionError: return: 'input da41988d' absent from completed screen: ['OUTER_BASELINE', '', '    Arrangement could not be verified', '', 'VIEWER_STATUS_0', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '']

exit: 1
```

### stopped

```text
$ timeout 180s unshare --user --map-root-user --mount --propagation private --pid --fork --kill-child --mount-proc --net /bin/sh /workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/pane-transfer-primary/isolated-test.sh /usr/bin/python3 /workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/pane-transfer-primary/t3-checkpoint-v2/smoke_terminal_pane_transfer.py /workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/pane-transfer-primary/candidate-v1/soda --isolated
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/pane-transfer-primary/t3-checkpoint-v2/smoke_terminal_pane_transfer.py", line 463, in <module>
    main(str(binary), log)
  File "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/pane-transfer-primary/t3-checkpoint-v2/smoke_terminal_pane_transfer.py", line 451, in main
    run(root / name, log / name)
  File "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/pane-transfer-primary/t3-checkpoint-v2/smoke_terminal_pane_transfer.py", line 432, in <lambda>
    ('stopped', lambda r,l: stopped_case(soda,r,l)),
                            ^^^^^^^^^^^^^^^^^^^^^^
  File "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/pane-transfer-primary/t3-checkpoint-v2/smoke_terminal_pane_transfer.py", line 387, in stopped_case
    normal(tty, live, log, 'selected-live', after=offset)
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_workspace_management.py", line 17, in normal
    return frame(tty, 'input ' + pane[:8], log, name, after=after,
           ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_tab_management.py", line 58, in frame
    assert remaining > 0, f'{name}: {text!r} absent from completed screen: {current["lines"]!r}'
           ^^^^^^^^^^^^^
AssertionError: selected-live: 'input 7a42156c' absent from completed screen: ['Local / Ctrl+B m / Selected stopped 8adb0b38 / Ctrl+B Tab / Sodashitsu tab 6762bf88 / view', '7a42156c terminal                                                 > 8adb0b38 selected stopped', 'CHILD_12                                                          ', '                                                                  ', '                                                                  ', '                                                                  ', '                                                                  ', '                                                                  ', '                                                                  ', '                                                                  ', '                                                                  ', '                                                                  ', '                                                                  ', '                                                                  ', '                                                                  ', '                                                                  ', '                                                                  ', '                                                                  ', '                                                                  ', '                                                                  ', '                                                                  ', '                                                                  ', '                                                                  ', '                                                                  ', '                                                                  ', '                                                                  ', '                                                                  ', '                                                                  ', '                                                                  ', '                                                                  ', '                                                                  ', '                                                                  ', '                                                                  ', '                                                                  ', '                                                                  ', '                                                                  ', '                                                                  ', '                                                                  ', '                                                                  ', '                                                                  ', '                                                                  ', '                                                                  ', '                                                                  ']

exit: 1
```

## T3 チェックポイントv3

stopped／different-worktree／focus-difference／protectedは4件pass。smallは取消後の24列見出しから省略されたIDを第0行に要求し、staleはPrepare拒否後の取消キーを送らず安全終了を要求して失敗した。修正前の実出力を保持する。

### small

```text
$ timeout 180s unshare --user --map-root-user --mount --propagation private --pid --fork --kill-child --mount-proc --net /bin/sh /workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/pane-transfer-primary/isolated-test.sh /usr/bin/python3 /workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/pane-transfer-primary/t3-checkpoint-v3/smoke_terminal_pane_transfer.py /workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/pane-transfer-primary/candidate-v1/soda --isolated
READY initial pane_ack request {'pane_id': 'f3f68a8f-06bb-45d0-8258-e1f6059fea42', 'run_id': 'c1674a0f-8d2f-47d6-991f-5f7fe6819aad', 'sequence': '1'}
READY raw PTY fence received GIT_READY_51120dc623174958954ae57fcec4bc8e baseline bytes 42
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/pane-transfer-primary/t3-checkpoint-v3/smoke_terminal_pane_transfer.py", line 564, in <module>
    main(str(binary), log)
  File "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/pane-transfer-primary/t3-checkpoint-v3/smoke_terminal_pane_transfer.py", line 552, in main
    run(root / name, log / name)
  File "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/pane-transfer-primary/t3-checkpoint-v3/smoke_terminal_pane_transfer.py", line 531, in <lambda>
    ('small', lambda r,l: small_case(soda,r,l)),
                          ^^^^^^^^^^^^^^^^^^^^
  File "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/pane-transfer-primary/t3-checkpoint-v3/smoke_terminal_pane_transfer.py", line 353, in small_case
    assert remaining > 0, current
           ^^^^^^^^^^^^^
AssertionError: {'active': 'alternate', 'history': 0, 'cursor': [23, 4], 'cursorHidden': True, 'lines': ['Local / Ctrl+B m / input', '> f3f68a8f active', 'CHILD_11               █', 'RESPONSE_GIT_READY_5112│', '                       │'], 'colors': [[None, None, None, None, None, None, None, None, None, None, None, None, None, None, None, None, None, None, None, None, None, None, None, None], [None, None, None, None, None, None, None, None, None, None, None, None, None, None, None, None, None, None, None, None, None, None, None, None], [16316658, 16316658, 16316658, 16316658, 16316658, 16316658, 16316658, 16316658, 16316658, 16316658, 16316658, 16316658, 16316658, 16316658, 16316658, 16316658, 16316658, 16316658, 16316658, 16316658, 16316658, 16316658, 16316658, 16316658], [16316658, 16316658, 16316658, 16316658, 16316658, 16316658, 16316658, 16316658, 16316658, 16316658, 16316658, 16316658, 16316658, 16316658, 16316658, 16316658, 16316658, 16316658, 16316658, 16316658, 16316658, 16316658, 16316658, 16316658], [16316658, 16316658, 16316658, 16316658, 16316658, 16316658, 16316658, 16316658, 16316658, 16316658, 16316658, 16316658, 16316658, 16316658, 16316658, 16316658, 16316658, 16316658, 16316658, 16316658, 16316658, 16316658, 16316658, 16316658]], 'inverse': [[False, False, False, False, False, False, False, False, False, False, False, False, False, False, False, False, False, False, False, False, False, False, False, False], [False, False, False, False, False, False, False, False, False, False, False, False, False, False, False, False, False, False, False, False, False, False, False, False], [False, False, False, False, False, False, False, False, False, False, False, False, False, False, False, False, False, False, False, False, False, False, False, False], [False, False, False, False, False, False, False, False, False, False, False, False, False, False, False, False, False, False, False, False, False, False, False, False], [False, False, False, False, False, False, False, False, False, False, False, False, False, False, False, False, False, False, False, False, False, False, False, False]]}

exit: 1
```

### stale

```text
$ timeout 180s unshare --user --map-root-user --mount --propagation private --pid --fork --kill-child --mount-proc --net /bin/sh /workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/pane-transfer-primary/isolated-test.sh /usr/bin/python3 /workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/pane-transfer-primary/t3-checkpoint-v3/smoke_terminal_pane_transfer.py /workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/pane-transfer-primary/candidate-v1/soda --isolated
READY initial pane_ack request {'pane_id': '119fe24b-b2c5-45dd-a8a8-6108749cdd37', 'run_id': '5d2c0bf3-62d3-4355-bd88-6ee6d6ec3e38', 'sequence': '1'}
READY raw PTY fence received GIT_READY_ddd7d001ebae4d7fbc771a952492de98 baseline bytes 42
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/pane-transfer-primary/t3-checkpoint-v3/smoke_terminal_pane_transfer.py", line 564, in <module>
    main(str(binary), log)
  File "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/pane-transfer-primary/t3-checkpoint-v3/smoke_terminal_pane_transfer.py", line 552, in main
    run(root / name, log / name)
  File "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/pane-transfer-primary/t3-checkpoint-v3/smoke_terminal_pane_transfer.py", line 534, in <lambda>
    ('stale', lambda r,l: stale_case(soda,r,l)),
                          ^^^^^^^^^^^^^^^^^^^^
  File "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/pane-transfer-primary/t3-checkpoint-v3/smoke_terminal_pane_transfer.py", line 264, in stale_case
    tty.until(b'Arrangement could not be verified', offset, timeout=30)
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_viewer.py", line 421, in until
    self.receive(left, marker)
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_viewer.py", line 425, in receive
    assert ready, f"outer PTY did not display {marker!r}"
           ^^^^^
AssertionError: outer PTY did not display b'Arrangement could not be verified'

exit: 1
```

## 旧経路の検証ドライバーの修正

rootが作成した検証ドライバーの引数順が既存fixtureのimport時規則（argv[1]が製品binary）に合わず、8件とも製品起動前に失敗した。製品の退行・合格件数には含めない。実行8件の全コマンドと生出力は[記録](evidence/legacy-driver-v1-failures.json)。最初の実出力:

```text
$ timeout 180s unshare --user --map-root-user --mount --propagation private --pid --fork --kill-child --mount-proc --net /bin/sh /workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/pane-transfer-primary/isolated-test.sh /usr/bin/python3 /workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/pane-transfer-primary/legacy-case.py arrangement-default /workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/pane-transfer-primary/candidate-v1/soda /workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/pane-transfer-primary/legacy-v1/logs/arrangement-default
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/pane-transfer-primary/legacy-case.py", line 3, in <module>
    import smoke_terminal_pane_arrangement as a
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_pane_arrangement.py", line 10, in <module>
    from smoke_terminal_workspace_management import setup, normal, one_outer_read, held_ok
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_workspace_management.py", line 10, in <module>
    from smoke_terminal_tab_management import (INNER, COLUMNS, ROWS, OPEN, fixture, login,
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_tab_management.py", line 20, in <module>
    from terminal_git_readiness import ready as ack_ready
  File "/workspaces/sodashiitsu-rust/scripts/terminal_git_readiness.py", line 9, in <module>
    from smoke_terminal_agent_fork import LocalTap
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_agent_fork.py", line 21, in <module>
    from smoke_agent_fork import captured_notice_bytes, git_at, notice_command, readiness_command, ready
  File "/workspaces/sodashiitsu-rust/scripts/smoke_agent_fork.py", line 17, in <module>
    from smoke_graph_lineage import attach
  File "/workspaces/sodashiitsu-rust/scripts/smoke_graph_lineage.py", line 13, in <module>
    from smoke_operator_requests import call, login, server, setup_screen
  File "/workspaces/sodashiitsu-rust/scripts/smoke_operator_requests.py", line 21, in <module>
    BINARY = Path(sys.argv[1]).resolve(strict=True)
             ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
  File "/usr/lib/python3.12/pathlib.py", line 1242, in resolve
    s = self._flavour.realpath(self, strict=strict)
        ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
  File "<frozen posixpath>", line 432, in realpath
  File "<frozen posixpath>", line 476, in _joinrealpath
FileNotFoundError: [Errno 2] No such file or directory: 'arrangement-default'

exit: 1
```

## T3完了時の判定と受け入れ基準

コミット前の実TTY20シナリオは、変更されない製品候補 `06c413b5cd0cfadee90382adfe426cded3d19365d40e9c9a2d0e0eff00116af5` に対し、[各固定チェックポイント](evidence/t3-precommit-cases.json)で実行した。通常4経路の再起動、停止選択、実ACK・最終Verify、応答不明、固定／実SSHを含む。既存の配置4件、ペイン管理2件、タブ／workspace管理各1件も同じ候補で[全8件pass](evidence/legacy-regressions-v2.json)。最終スクリプトとhelperの[161入力](evidence/t3-final-sources.json)、製品のRust/Cargo1227入力を再照合した。`sh -n scripts/smoke` と `git diff --check` はexit0。正式な `aidev smoke` はT3コミット後に行う（D10）。

以下はコミット前検証の対応であり、work全体の最終受入は正式smoke／独立レビュー後に確定する。

| 基準 | 検証済みの経路・観測 |
|---|---|
| AC1 | same-existing／cross-existing／source-other-tab。予約split、元の先ペインが左・移すペインが右、保存focus、完成VT、既存run/PIDを照合。T1 domainとactorも参照。 |
| AC2 | same-new／cross-new。予約tab UUID、同じ端末UUID・run/PID、同WS親の維持と新focus、保存／通常再起動を照合。 |
| AC3 | source-other-tab、siblings、4通常経路。空tab／空workspaceの整理、元の別tab・兄弟、同WS新tab作成後の親と全実行の保持を照合。 |
| AC4 | 全通常経路のrun/PID/fresh receipt／保存・再起動、stoppedのinput:nullと明示live選択。T1 hiddenrun採取とcompletion/report継続も参照。 |
| AC5 | different-worktree／protectedで実UI理由と0Apply、T1の実Git（同一・linked・unborn・非Git・位置変更・失敗）、binding保護を照合。 |
| AC6 | focus-difference、staleの非表示run更新後の拒否・安全終了、T1の旧notice/reply/flight/graph/operatorと新watchの検証。 |
| AC7 | gates／lost／before-sendでApply一回、Beforeしか見えない間の入力停止、予定Afterでの復帰。T1の受付後切断・未置換／置換済み保存異常。 |
| AC8 | defaultとABSの通常起動、fixed-pane／fixed-tab／実remoteでM拒否、管理要求0・同じ物理readの通常入力receipt。 |
| AC9 | TUI全266件と既存経路8件。配置・分割・選択・拡大・tab/workspace管理を共有gate変更後に実行。 |
| AC-I1 | 全通常経路・cancel・small・protected。開始キー、種類／候補一覧、IDと元、取消後の保存無変更。 |
| AC-I2 | 確認の空親表示、単独y、同read Enter/y／yEXTRA／paste／mouse拒否とcancel。単独キー条件の実負対照も参照。 |
| AC-I3 | 64候補の末尾、smallの確定抑止・取消、TUI長名／衝突ID／5行表示・拡大案内。 |
| AC-I4 | gates／stoppedの実candidate pane_confirm／ACK／最終Verify、fresh receiptと明示選択。TUI実Viewerの最終FrameWitnessと実負対照。 |
| AC-I5 | 同read段階遷移、cancelの尾、gatesの分割paste／pre/postACK／最終Verify待機mouse、before-sendの保留入力と復帰後fresh receipt。TUI共有境界全体も参照。 |

Linuxローカル通常TUIが本workの受入範囲。遠隔の構造編集や他OSは追加対象ではなく、未検証の対象を受入済みとは扱わない。Node互換／移行処理は追加していない。このコミット前記録の時点では正式smokeは未実施。

## 正式起動確認（test工程）

コミット `b1607f0ecd5c5715bb19d399b138ccdf37a23700` の作業フォルダ外worktreeで、同じ固定製品の最終版20シナリオがpass（87.63秒）。Rust/Cargo1227入力と検証用161入力は実行前後とも一致。rootのaidev設定はcmp／SHA／modeで復元した。[固定・起動・復元の全記録](evidence/formal-smoke.json)。全14 ACの検証結果が揃い、最終結果はRust316件＋実TTY20件＋既存8件＝344件pass、失敗0、skip0。正式smokeの同じ20件を別の20件として重複加算しない。正式ラウンドでは失敗は発生していない。独立最終レビューも指摘0件で通過した。

```text
$ ./scripts/aidev smoke
smoke: 20261129-native-tui-pane-transfer
$ cd /workspaces/sodashiitsu-rust-smoke-pane-transfer && ./scripts/smoke --tui-pane-transfer
{"completed": ["default-same-existing"]}
{"completed": ["default-same-existing", "absolute-same-new"]}
{"completed": ["default-same-existing", "absolute-same-new", "absolute-cross-existing"]}
{"completed": ["default-same-existing", "absolute-same-new", "absolute-cross-existing", "absolute-cross-new"]}
{"completed": ["default-same-existing", "absolute-same-new", "absolute-cross-existing", "absolute-cross-new", "protected"]}
READY initial pane_ack request {'pane_id': '6f5cbfeb-05f8-4da8-9ecb-2874a5d739dc', 'run_id': '2553fcba-cc5a-4f84-b817-efb3b75cce96', 'sequence': '1'}
READY raw PTY fence received GIT_READY_d6442ea7d946490587895d354b89dfb8 baseline bytes 42
{"completed": ["default-same-existing", "absolute-same-new", "absolute-cross-existing", "absolute-cross-new", "protected", "64"]}
READY initial pane_ack request {'pane_id': '70422764-084e-4127-af3e-c40d945cc812', 'run_id': 'b36b6d08-7048-4232-8239-e5051da50636', 'sequence': '1'}
READY raw PTY fence received GIT_READY_abfc03e09b1d4f9eaef9b2a89c5daf4b baseline bytes 42
{"completed": ["default-same-existing", "absolute-same-new", "absolute-cross-existing", "absolute-cross-new", "protected", "64", "small"]}
{"completed": ["default-same-existing", "absolute-same-new", "absolute-cross-existing", "absolute-cross-new", "protected", "64", "small", "stopped"]}
READY initial pane_ack request {'pane_id': '4d2ca3e5-fa24-4dd8-9fe5-984caa89b9f6', 'run_id': 'aefe26f1-21f4-401f-b03f-1788112ceeb6', 'sequence': '1'}
READY raw PTY fence received GIT_READY_350264dbd46e424c910928edd609ac71 baseline bytes 42
{"completed": ["default-same-existing", "absolute-same-new", "absolute-cross-existing", "absolute-cross-new", "protected", "64", "small", "stopped", "cancel"]}
READY initial pane_ack request {'pane_id': '777f62d0-49ea-449d-b54e-0949ac57678b', 'run_id': '2a00865e-898d-4789-a595-54099fa75a31', 'sequence': '1'}
READY raw PTY fence received GIT_READY_e1813819389e488f9cf37895ba6f76d4 baseline bytes 42
{"completed": ["default-same-existing", "absolute-same-new", "absolute-cross-existing", "absolute-cross-new", "protected", "64", "small", "stopped", "cancel", "stale"]}
READY initial pane_ack request {'pane_id': 'ebeac771-9430-4901-8e1f-799fa73279d5', 'run_id': '0ecd7590-a5dc-4038-a0a4-643494fdd58e', 'sequence': '1'}
READY raw PTY fence received GIT_READY_8c0c64ce31bc44c78e82ffda784c1068 baseline bytes 42
{"completed": ["default-same-existing", "absolute-same-new", "absolute-cross-existing", "absolute-cross-new", "protected", "64", "small", "stopped", "cancel", "stale", "different-worktree"]}
READY initial pane_ack request {'pane_id': 'ee617a44-80b4-48ba-b71a-877e9fc346b6', 'run_id': '88c27a69-31cc-4ee4-93a2-505b5c90cebc', 'sequence': '1'}
READY raw PTY fence received GIT_READY_7e8b55af6dc841efabbb3c601fd86bce baseline bytes 42
{"completed": ["default-same-existing", "absolute-same-new", "absolute-cross-existing", "absolute-cross-new", "protected", "64", "small", "stopped", "cancel", "stale", "different-worktree", "source-other-tab"]}
READY initial pane_ack request {'pane_id': '60f26a88-37fb-484a-b04c-7cdcea542343', 'run_id': '00395964-12c4-4841-8e10-f2d1e9be4f44', 'sequence': '1'}
READY raw PTY fence received GIT_READY_29a732df7ea144188412ef586836f3ae baseline bytes 42
{"completed": ["default-same-existing", "absolute-same-new", "absolute-cross-existing", "absolute-cross-new", "protected", "64", "small", "stopped", "cancel", "stale", "different-worktree", "source-other-tab", "focus-difference"]}
READY initial pane_ack request {'pane_id': '9abfb011-eaca-4320-b5b6-3a91bde71037', 'run_id': 'afffefe1-c6f2-44c1-ad41-3a9842f1f447', 'sequence': '1'}
READY raw PTY fence received GIT_READY_59ee154cfbff4665b247a93dc6a82a6a baseline bytes 42
{"completed": ["default-same-existing", "absolute-same-new", "absolute-cross-existing", "absolute-cross-new", "protected", "64", "small", "stopped", "cancel", "stale", "different-worktree", "source-other-tab", "focus-difference", "siblings"]}
READY initial pane_ack request {'pane_id': '143d4fe7-e681-4ab3-ac07-e70c74995f89', 'run_id': '8cc5cf0f-c93b-4fcc-b6d4-ca9aee0b27be', 'sequence': '1'}
READY raw PTY fence received GIT_READY_5a5ec59db07e422a82906d189dd55ac3 baseline bytes 42
{"completed": ["default-same-existing", "absolute-same-new", "absolute-cross-existing", "absolute-cross-new", "protected", "64", "small", "stopped", "cancel", "stale", "different-worktree", "source-other-tab", "focus-difference", "siblings", "before-send"]}
READY initial pane_ack request {'pane_id': '52c0c90d-47ea-4081-a194-b5d28949ae57', 'run_id': 'b6a6d911-85ce-4d2c-88eb-c9406ffb23f8', 'sequence': '1'}
READY raw PTY fence received GIT_READY_a71556758bce481e99498a6a6cda3e22 baseline bytes 42
{"completed": ["default-same-existing", "absolute-same-new", "absolute-cross-existing", "absolute-cross-new", "protected", "64", "small", "stopped", "cancel", "stale", "different-worktree", "source-other-tab", "focus-difference", "siblings", "before-send", "gates"]}
READY initial pane_ack request {'pane_id': '69e32459-5ff9-4bab-b83d-73e8f34221e6', 'run_id': 'a5d0f876-dd63-4793-af51-b6b7b38729bf', 'sequence': '1'}
READY raw PTY fence received GIT_READY_e61a7e97d3ad4196a14f1c21f25caa54 baseline bytes 42
{"completed": ["default-same-existing", "absolute-same-new", "absolute-cross-existing", "absolute-cross-new", "protected", "64", "small", "stopped", "cancel", "stale", "different-worktree", "source-other-tab", "focus-difference", "siblings", "before-send", "gates", "lost"]}
{"completed": ["default-same-existing", "absolute-same-new", "absolute-cross-existing", "absolute-cross-new", "protected", "64", "small", "stopped", "cancel", "stale", "different-worktree", "source-other-tab", "focus-difference", "siblings", "before-send", "gates", "lost", "fixed-pane"]}
{"completed": ["default-same-existing", "absolute-same-new", "absolute-cross-existing", "absolute-cross-new", "protected", "64", "small", "stopped", "cancel", "stale", "different-worktree", "source-other-tab", "focus-difference", "siblings", "before-send", "gates", "lost", "fixed-pane", "fixed-tab"]}
READY initial pane_ack request {'pane_id': 'aab78087-8504-4d3b-98c2-74c4f9936282', 'run_id': '008fa5cb-e8bf-4072-be7a-2bf24ec468f7', 'sequence': '1'}
READY raw PTY fence received GIT_READY_f59b8e3bd6c84040ac44891ffe1152dc baseline bytes 42
{"completed": ["default-same-existing", "absolute-same-new", "absolute-cross-existing", "absolute-cross-new", "protected", "64", "small", "stopped", "cancel", "stale", "different-worktree", "source-other-tab", "focus-difference", "siblings", "before-send", "gates", "lost", "fixed-pane", "fixed-tab", "remote"]}
smoke: pass (exit 0)

```
