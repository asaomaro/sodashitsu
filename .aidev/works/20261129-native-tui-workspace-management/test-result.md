# テスト結果: 通常 TUI のワークスペース管理

## 状態

T1 検証中。root が凍結した1114ファイル（source-freeze-t1-v1.json）の候補で domain operations 8件、protocol local_tui 5件が合格。サーバーreleaseビルドと private bridge 9 件・共有結果分類1件が合格。関連23件の一次検証が完了し、T1独立点検は指摘0件。実TTY・別worktree smoke・cross・独立最終reviewは未実施。証跡は `.git/aidev-notification-fixtures/workspace-management-primary/`。

## 実行したもの

- `cargo test --release --locked -p sodashitsu-domain --test operations`: 8 passed / 0 failed / 0 skipped。domain-positive-v1.log/json。
- `cargo test --release --locked -p sodashitsu-protocol --features json --lib --no-run --message-format=json`: releaseビルド合格、protocol-build-v1.log/json。
- 保存した同じ `positive-t1-v1/protocol-tests local_tui::tests:: --test-threads=1`: 5 passed / 0 failed / 0 skipped。protocol-positive-v1.log/json。候補のSHA/modeはpositive-t1-v1-protocol.json。

- `cargo test --release --locked -p sodashitsu-server --lib --no-run --message-format=json`: releaseビルド合格、server-build-v1.log/json。
- 保存した同じ `positive-t1-v1/server-tests runtime::bridge::local_tui::tests:: --test-threads=1`: 9 passed / 0 failed / 0 skipped。server-positive-v1-bridge.log/json。
- 同じ保存binaryの `applied_errors_are_unknown_and_incomplete_shutdown_faults_service --test-threads=1`: 1 passed / 0 failed / 0 skipped。server-positive-v1-classification.log/json。旧タブと新workspaceが共有する分類を確認。

合計23 unique。ビルド、点検、将来の再実行は件数へ加算しない。[T1証跡](evidence/t1-verification.json)

## 失敗の証跡

この段階では失敗を観測していない。本ラウンドの23件は合格。全機能の受入ではない。

## 起動確認（smoke）

未実施。

## 未検証の穴

- T2/T3、負対照、別worktree起動、cross、独立最終reviewは未完了。
- app所有workspace保護、停止表示の空run、workspace経路のspawn rollback、停止後失敗の物理的な注入はT1初期試験に含まれない。共有する既存topology/分類の検証とT3での観測を照合し、追加検証と残る制限を確定する。

## T1の検証補強（未実行）

TUI実装と別ファイルで、app所有workspaceの終了拒否とラベル変更許容を純粋計画で確認する試験、停止した表示元の空runでのinspect/改名、受付後切断で作られた子のrunning/PID生存確認を準備した。これらは初期23件の保存済みバイナリに含まれない。T2/T3のソース固定後に追加のserver候補で検証し、実行前に合格へ数えない。T1の製品コード・wireは不変更。

## TUI初回の失敗: 新しいキー割り当てと旧テスト

新たに割り当てた Ctrl+B N を、既存の移動キー試験が未対応として期待していた。新しい作成操作へルーティングされることを期待し、Ctrl修飾nや貼付けなどの旧検証は維持する。製品コードを元へ戻してテストを合わせない。原ログ tui-positive-v1-1.log/json、終了101。

```text
$ /workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/workspace-management-primary/positive-t2-v1/tui-tests interactive::tests:: --test-threads=1
failures:

---- interactive::tests::only_enabled_ready_input_routes_unmodified_tab_navigation_keys stdout ----

thread 'interactive::tests::only_enabled_ready_input_routes_unmodified_tab_navigation_keys' (937913) panicked at crates/tui/src/interactive.rs:883:9:
assertion failed: input.read(b"\x02N").is_none()
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    interactive::tests::only_enabled_ready_input_routes_unmodified_tab_navigation_keys

test result: FAILED. 27 passed; 1 failed; 0 ignored; 0 measured; 206 filtered out; finished in 0.00s

```

## TUI初期凍結 v2 の結果

input37、interactive28、connection/tab16、tab分類1、workspace分類1、tab draft/確認2、所有境界14、workspace画面2 の計101 uniqueが合格。tui-positive-v2-0〜11.log/json。旧uppercaseNの期待値だけを修正後に新候補で確認した。D9の長名でUUIDが隠れる描画へ実際に戻したrelease負対照は意図したassertで失敗101、実cmp0・SHA/mode一致で復元し、同じ保存正例v2の該当試験が再合格した。

D10で同一tab再表示時の既存tab_return消去をrootが追加発見し、現在はその修正・追加試験中。この101件だけで最終TUI受入にせず、新しい凍結で追加検証する。

```text
$ /home/asaomaro/.cargo/bin/cargo test --release --locked -p sodashitsu-tui --lib confirmation_shows_impact_and_sanitizes_label -- --test-threads=1
running 1 test
test view::tab::workspace_management::tests::confirmation_shows_impact_and_sanitizes_label ... FAILED

failures:

---- view::tab::workspace_management::tests::confirmation_shows_impact_and_sanitizes_label stdout ----

thread 'view::tab::workspace_management::tests::confirmation_shows_impact_and_sanitizes_label' (943299) panicked at crates/tui/src/view/tab/workspace_management.rs:637:9:
long labels cannot hide the close target identity
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    view::tab::workspace_management::tests::confirmation_shows_impact_and_sanitizes_label

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 233 filtered out; finished in 0.00s

error: test failed, to rerun pass `-p sodashitsu-tui --lib`
```

## TUI v3: 同じtabの再表示とReturnの回帰

D10修正後、保存した同じv3バイナリで関連102 uniqueが合格。D9のv2からの再実行は加算しない。旧無条件clearへ戻したrelease実負対照は次のassertで失敗し、実cmp0・SHA/mode一致で復元後、同じ保存正例v3の該当試験が再合格した。[T2検証](evidence/t2-verification.json)

```text
$ /home/asaomaro/.cargo/bin/cargo test --release --locked -p sodashitsu-tui --lib redisplaying_same_tab_keeps_tab_return_but_changing_scope_clears_it -- --test-threads=1
running 1 test
test view::tab::machine::ownership_tests::redisplaying_same_tab_keeps_tab_return_but_changing_scope_clears_it ... FAILED

failures:

---- view::tab::machine::ownership_tests::redisplaying_same_tab_keeps_tab_return_but_changing_scope_clears_it stdout ----

thread 'view::tab::machine::ownership_tests::redisplaying_same_tab_keeps_tab_return_but_changing_scope_clears_it' (954071) panicked at crates/tui/src/view/tab/machine/ownership_tests.rs:1510:5:
redisplaying the same tab must preserve its return proof
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    view::tab::machine::ownership_tests::redisplaying_same_tab_keeps_tab_return_but_changing_scope_clears_it

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 234 filtered out; finished in 0.00s

error: test failed, to rerun pass `-p sodashitsu-tui --lib`
```

現時点の検証済みは初期T1の23件＋TUIの102件＝125 unique。追加server試験と実TTY・結合検証は未完了であり、正式進捗へ加算していない。
