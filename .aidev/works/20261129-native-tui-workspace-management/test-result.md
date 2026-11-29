# テスト結果: 通常 TUI のワークスペース管理

## 状態

製品実装とT3 fixtureが完成し、Rust126件と実TTY37経路（新規10＋既存回帰27）の計163 uniqueが合格、失敗0・skip0。実際に検出した見出し退行は修正済み。cross独立点検は指摘0件。正式別worktree smokeも合格し、fresh finalはR1 should1を修正しR2残指摘0。固定重みのworkspace-managementを正式受入へ更新済み。以下のv1/v2節は途中の検証履歴であり、最新の判定は末尾の最終候補節を参照。原証跡は `.git/aidev-notification-fixtures/workspace-management-primary/`。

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

コミットf7bbafc5の別worktreeで凍結1121ファイルの一致を照合し、候補v2の同じ実TTY10経路を正式aidev smokeで合格。ビルドの追加と件数の重複加算はない。元configは実cmp0・SHA/mode一致で復元。

```text
$ ./scripts/aidev smoke
smoke: 20261129-native-tui-workspace-management
$ cd /workspaces/sodashiitsu-rust-smoke-workspace-management && ./scripts/smoke --tui-workspace-management
READY initial pane_ack request {'pane_id': '6808c39d-2f3d-4b5e-a0c4-66b424c4db16', 'run_id': '039396a9-eab6-4eba-af57-f9cd57e07afc', 'sequence': '1'}
READY raw PTY fence received GIT_READY_e3c9e258b594413a875b05b7f5ee4b8a baseline bytes 42
READY initial pane_ack request {'pane_id': 'b7da4d01-b987-4ce9-b5ea-3d050b31df59', 'run_id': '02d1ae45-5830-41a6-81b8-84262d7ab905', 'sequence': '1'}
READY raw PTY fence received GIT_READY_2f19ccd217df43f6ba3f85e4d2ace973 baseline bytes 42
READY initial pane_ack request {'pane_id': '05d67167-d59f-449c-a091-c824c382c722', 'run_id': 'c099a42c-f466-4182-bd70-2717bddbeb3a', 'sequence': '1'}
READY raw PTY fence received GIT_READY_51ded6fcdd444580a7b97096473c9c61 baseline bytes 42
READY initial pane_ack request {'pane_id': 'ba9f94f6-da10-4000-9447-3eea2d0774fa', 'run_id': '6d609d0b-a352-49d8-86aa-2a570b38e6fc', 'sequence': '1'}
READY raw PTY fence received GIT_READY_6197732d90c84f2caf8e6913ff19f6fa baseline bytes 42
READY initial pane_ack request {'pane_id': 'd04a0df9-ede4-4c22-ac17-1c6370b7aaf3', 'run_id': '338a802c-a69b-4570-8901-3d479a5a89cd', 'sequence': '1'}
READY raw PTY fence received GIT_READY_41700b5afbee4e26bac3e83f77f8a2a2 baseline bytes 42
READY initial pane_ack request {'pane_id': '163348c4-d504-4d09-a772-a29e21ba552a', 'run_id': '1dd19074-04a0-4bc3-bcf0-060354b7b2f1', 'sequence': '1'}
READY raw PTY fence received GIT_READY_d186dc33a6174ef2b562396d99bbcfbe baseline bytes 42
ok workspace management: 10 named scenarios completed
smoke: pass (exit 0)
```


## 未検証の穴

- 本workはLinux手元の通常TUIでの管理が対象。Windows/macOS、遠隔・固定tabでの管理は受入範囲外（後二者は拒否と通常入力を実TTYで検証）。
- 物理的な停止後Busy・保存障害を新workspace経路へ直接注入する試験は行っていない。既存apply_change_report/topologyの共通経路と、適用後失敗を不明にする分類試験・ソース照合を根拠とし、これらの障害注入まで実測済みとはしない。
- app所有workspace保護は純粋計画試験で検証し、実privateからappを終了するE2Eとは扱わない。停止run、起動拒否、切断継続は後続server/TTY試験で補完済み。
- formal別worktree smokeは合格。fresh finalはR1 should1を修正しR2残指摘0。

## T1の検証補強（準備時点の履歴、後続v2で合格）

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

## 実TTY初回: 確認画面を途中まで読んだfixture

既定入口は一連操作を通過したが、明示入口のcreate確認で、fixtureがタイトルだけを見て画面を完成と判定した。保存screenのshell行が途中で、footerも未到着だった。製品のcwd/shell値の不一致と決め付けず、同じVT観測器で操作ごとの最終行とcursor状態まで待つ条件へ直す。固定候補のRustは不変更。原ログはtty-positive-v1.log/json、終了1。

```text
$ ./scripts/smoke --tui-workspace-management
READY initial pane_ack request {'pane_id': '15ef5803-c4d1-4dce-96ff-9c5f55894c8a', 'run_id': '62e668cd-4703-45b5-8630-3f273ac126f0', 'sequence': '1'}
READY raw PTY fence received GIT_READY_dc026e9f3c7f4f1fa2695cd098ed1d6e baseline bytes 42
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_workspace_management.py", line 507, in <module>
    main(str(binary), log)
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_workspace_management.py", line 489, in main
    run_case(soda, root / 'explicit', log / 'explicit', True)
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_workspace_management.py", line 126, in run_case
    create_dialog(tty, root, program, origin, log)
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_workspace_management.py", line 86, in create_dialog
    assert 'cwd: ' + str(root) in lines and 'shell: ' + str(program) in lines
           ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
AssertionError
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_workspace_management.py", line 509, in <module>
    subprocess.run(['unshare', '--user', '--map-root-user', '--mount', '--propagation', 'private',
  File "/usr/lib/python3.12/subprocess.py", line 571, in run
    raise CalledProcessError(retcode, process.args,
subprocess.CalledProcessError: Command '['unshare', '--user', '--map-root-user', '--mount', '--propagation', 'private', '--pid', '--fork', '--kill-child', '--mount-proc', '--net', '/usr/bin/python3', '/workspaces/sodashiitsu-rust/scripts/smoke_terminal_workspace_management.py', '/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/workspace-management-primary/candidate-v1/soda', '--isolated']' returned non-zero exit status 1.
```

## 実TTY再実行: 再起動後のfixture認証

両通常入口・応答喪失・起動拒否を通過後、保存再起動のfixtureが、初回だけ返されるtokenを再起動時の空値で上書きしてloginに失敗した。既存タブ保存fixtureと同じく、初回tokenを保持して通常の認証を行う。Rustは不変更。

```text
$ ./scripts/smoke --tui-workspace-management
READY initial pane_ack request {'pane_id': '93ffd0fb-82fb-40a0-8b17-6fef4795e1f7', 'run_id': 'b9fd72db-dd93-426a-9189-d181752172dc', 'sequence': '1'}
READY raw PTY fence received GIT_READY_b9a05eca036b458996a607803984f7c1 baseline bytes 42
READY initial pane_ack request {'pane_id': 'e02bb092-05b1-4db6-b767-73a663fcaa40', 'run_id': '315ea836-6fb5-4c46-a424-f26cf83fd365', 'sequence': '1'}
READY raw PTY fence received GIT_READY_57f518004b994024b2150a26c042c439 baseline bytes 42
READY initial pane_ack request {'pane_id': '6f52a032-3402-4fd8-a059-166842c3ec69', 'run_id': '0cd22376-372b-457f-9744-fe2d389d25f7', 'sequence': '1'}
READY raw PTY fence received GIT_READY_29b07ab0e4b9433f9d3edc027425e781 baseline bytes 42
READY initial pane_ack request {'pane_id': 'b0a31ea0-2b06-4b02-9b55-f27dca9d14e7', 'run_id': 'df44eaa6-c318-444e-b275-3937569e8dac', 'sequence': '1'}
READY raw PTY fence received GIT_READY_fcbfa600c7794d37bac2db59fdc89261 baseline bytes 42
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_workspace_management.py", line 518, in <module>
    main(str(binary), log)
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_workspace_management.py", line 503, in main
    persistence_case(soda, root / 'persistence', log / 'persistence')
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_workspace_management.py", line 293, in persistence_case
    cookie = login(url, token)
             ^^^^^^^^^^^^^^^^^
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_viewer.py", line 396, in login
    assert status == 200
           ^^^^^^^^^^^^^
AssertionError
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_workspace_management.py", line 520, in <module>
    subprocess.run(['unshare', '--user', '--map-root-user', '--mount', '--propagation', 'private',
  File "/usr/lib/python3.12/subprocess.py", line 571, in run
    raise CalledProcessError(retcode, process.args,
subprocess.CalledProcessError: Command '['unshare', '--user', '--map-root-user', '--mount', '--propagation', 'private', '--pid', '--fork', '--kill-child', '--mount-proc', '--net', '/usr/bin/python3', '/workspaces/sodashiitsu-rust/scripts/smoke_terminal_workspace_management.py', '/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/workspace-management-primary/candidate-v1/soda', '--isolated']' returned non-zero exit status 1.
```

## 既存workspace移動の回帰検出（修正前）

同じ既存fixtureはmain保存候補で7経路合格したが、今回のcandidate-v1では51列へresize後の停止画面で失敗した。独立Terraの読解で、追加workspace名が停止状態より前にあり、画面見出しが `no running pan` までで切れる退行を確認した。fixtureの期待値を弱めず、状態をworkspace名より先に表示する。

```text
$ python3 scripts/smoke_terminal_workspace_navigation.py <candidate-v1/soda>
ok the shown number retained the same workspace after a preceding row disappeared
ok Escape, missing number, timeout and resize returned to the original workspace
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_workspace_navigation.py", line 190, in <module>
    main(binary)
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_workspace_navigation.py", line 133, in main
    picked(terminal, end, url, cookie, delta, b"no running pane")
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_workspace_navigation.py", line 78, in picked
    terminal.until(printed, after)
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_viewer.py", line 421, in until
    self.receive(left, marker)
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_viewer.py", line 425, in receive
    assert ready, f"outer PTY did not display {marker!r}"
           ^^^^^
AssertionError: outer PTY did not display b'no running pane'
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_workspace_navigation.py", line 192, in <module>
    subprocess.run(["unshare", "--user", "--map-root-user", "--mount", "--net", sys.executable,
  File "/usr/lib/python3.12/subprocess.py", line 571, in run
    raise CalledProcessError(retcode, process.args,
subprocess.CalledProcessError: Command '['unshare', '--user', '--map-root-user', '--mount', '--net', '/usr/bin/python3', '/workspaces/sodashiitsu-rust/scripts/smoke_terminal_workspace_navigation.py', '/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/workspace-management-primary/candidate-v1/soda', '--isolated']' returned non-zero exit status 1.
```

mainとの切分け: regression-workspace-baseline-v1.log/json、exit0、7経路合格。タブ移動6・分割5・タブ管理9は同candidate-v1で合格。

## 最終server v2と実TTY v3

- server-build-v2: releaseビルド合格。保存した同じ positive-server-v2/server-tests でprivate bridge9、app所有の純粋計画1、共有結果分類1が合格（server-positive-v2-0〜2.log/json）。停止runの空run inspect/改名と、受付後切断の保存完了・実PID生存を補強した。初期server10を重複加算しない。
- Rustはdomain8＋protocol5＋server11＋TUI102＝126 unique、失敗0、ignored0。
- 固定candidate-v1（SHA bd7d260b8c031858c553130d18d9148c7fed24326ba52100e7c39572f28892a1）、fixture凍結v4で `./scripts/smoke --tui-workspace-management`: exit0、42.40秒、10経路合格（tty-positive-v3.log/json）。通常2入口、適用済み応答喪失、起動拒否、通常保存再起動、最後の終了、停止run、固定tab、実SSH、作成元run交代後の安全終了。
- 原点/子PTYのfresh入力、番兵入力の不達、複数tab/paneの全子PID回収、停止・最後の自然終了とtermios復元を実測。preACKのゲートはpane_confirmを上流へ送る前の保留であり、ACK要求自体の保留とは扱わない。

## 背景run検知の実負対照

Digestから全子run情報を除く変更だけでreleaseを再ビルドし、実private試験が意図したassertで失敗した。元ソースの実cmp0、SHA/mode一致を確認後、同じ保存済み正例server-v2で同ケースが再合格した。

```text
$ <negative-server-background binary> private_workspace_management_checks_context_and_survives_disconnect --test-threads=1

running 1 test
test runtime::bridge::local_tui::tests::workspace_management::private_workspace_management_checks_context_and_survives_disconnect ... FAILED

failures:

---- runtime::bridge::local_tui::tests::workspace_management::private_workspace_management_checks_context_and_survives_disconnect stdout ----

thread 'runtime::bridge::local_tui::tests::workspace_management::private_workspace_management_checks_context_and_survives_disconnect' (3) panicked at crates/server/src/runtime/bridge/local_tui/tests/workspace_management.rs:200:5:
background restart invalidates context
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    runtime::bridge::local_tui::tests::workspace_management::private_workspace_management_checks_context_and_survives_disconnect

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 1453 filtered out; finished in 0.66s

```

復元・正例の証明: evidence/negative-server-background.json。コンパイル失敗を負対照へ数えていない。

## focus検知の実負対照

focusを確認digestから除く変更だけでreleaseビルドし、以下の意図したassertで失敗。実cmp0・SHA/mode復元後、同じ保存正例server-v2で同ケース再合格。evidence/negative-server-focus.json。

```text
$ <negative-server-focus binary> private_workspace_management_checks_context_and_survives_disconnect --test-threads=1

running 1 test
test runtime::bridge::local_tui::tests::workspace_management::private_workspace_management_checks_context_and_survives_disconnect ... FAILED

failures:

---- runtime::bridge::local_tui::tests::workspace_management::private_workspace_management_checks_context_and_survives_disconnect stdout ----

thread 'runtime::bridge::local_tui::tests::workspace_management::private_workspace_management_checks_context_and_survives_disconnect' (3) panicked at crates/server/src/runtime/bridge/local_tui/tests/workspace_management.rs:132:5:
None to focus invalidates context
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    runtime::bridge::local_tui::tests::workspace_management::private_workspace_management_checks_context_and_survives_disconnect

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 1453 filtered out; finished in 0.25s

```

## 最終候補v2の判定

見出し修正を含むsource-freeze-candidate-v5（旧v4から製品差分はtab.rsの見出し順だけ）からsoda-build-v2でreleaseビルドし、candidate-v2へ固定した。新featureのTTY10経路、既存workspace移動7、tab移動6、分割5、tab管理9が同じ固定candidate-v2で合格。対応ログ: tty-positive-v4、regression-workspace-v2、regression-tab-v2、regression-split-v2、regression-tab-management-v2（各.log/.json）。Rust126＋TTY37＝163 unique。再試行・負対照・起動確認の同ケース再実行は加算しない。

| 基準 | 判定と証明 |
|---|---|
| AC1 | pass: 両通常入口で作成、新UUIDと実子PTYのfresh応答、元run生存 |
| AC2 | pass: UTF-8の改名2回、通常再起動で同UUID・名前 |
| AC3 | pass: 全子tab/pane/PIDの終了、元runへの入力、最後の自然終了 |
| AC4 | pass: 配下差替え・背景run・None→focusでdigest拒否、取消と不正確定の不達 |
| AC5 | pass: spawn拒否、受付後切断の保存継続、適用済み応答喪失時の不明・再送なし、適用後分類 |
| AC6 | pass: 既存27経路、固定/実SSHで管理要求ゼロ・案内・通常入力 |
| AC-I1 | pass: 完成確認画面のUUID・配下数・cwd/shell・labelを照合 |
| AC-I2 | pass: Enter/pasteでclose不可、単独yのみ、取消は副作用なし |
| AC-I3 | pass: 外側TTYのみで管理と子/元PTYの入力 |
| AC-I4 | pass: run/layout/focus照合、pane_confirm保留中のACK未到着と入力不達、fresh入力 |
| AC-I5 | pass: 同read境界unitと、実TTYの取消/確定・後続番兵不達 |

server-v2はT1の追加testのみを反映し製品不変。TUI-v3の102件からの最終製品変更は見出しのみで、関連する完成VTの回帰と新機能全10経路を最終候補で再検証した。既に通った全unitの重複ビルドは行わない。

## D15の修正箇所だけ戻した負対照と復元

修正前のtab.rsへ戻し、対応する既ビルド候補v1で新しい現在画面assertを含む同fixtureを実行。製品の凍結差分はこの一ファイルだけで、両候補SHAも一致。実cmp0・SHA/modeで修正後へ復元し、同じ保存正例v2で再合格。evidence/negative-header.json。

```text
$ python3 scripts/smoke_terminal_workspace_navigation.py <candidate-v1/soda>
ok the shown number retained the same workspace after a preceding row disappeared
ok Escape, missing number, timeout and resize returned to the original workspace
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_workspace_navigation.py", line 193, in <module>
    main(binary)
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_workspace_navigation.py", line 133, in main
    picked(terminal, end, url, cookie, delta, b"no running pane")
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_workspace_navigation.py", line 78, in picked
    terminal.until(printed, after)
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_viewer.py", line 421, in until
    self.receive(left, marker)
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_viewer.py", line 425, in receive
    assert ready, f"outer PTY did not display {marker!r}"
           ^^^^^
AssertionError: outer PTY did not display b'no running pane'
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_workspace_navigation.py", line 195, in <module>
    subprocess.run(["unshare", "--user", "--map-root-user", "--mount", "--net", sys.executable,
  File "/usr/lib/python3.12/subprocess.py", line 571, in run
    raise CalledProcessError(retcode, process.args,
subprocess.CalledProcessError: Command '['unshare', '--user', '--map-root-user', '--mount', '--net', '/usr/bin/python3', '/workspaces/sodashiitsu-rust/scripts/smoke_terminal_workspace_navigation.py', '/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/workspace-management-primary/candidate-v1/soda', '--isolated']' returned non-zero exit status 1.
```

## 最終レビューR1: 終了予告の補強

最後の確認画面にTUI終了の予告がなかったため、`Last workspace: TUI will exit`（28列）へ変更。wire/状態処理は不変更。独立R2は残指摘0。source-freeze-candidate-v6からcandidate-v3をreleaseビルドし、最後/停止workspaceの完成画面・自然終了・空状態・TTY復元の2ケース合格。旧文言だけへ戻し、対応する既ビルドcandidate-v2で同じ完成画面assertが失敗。実cmp0・SHA/mode復元後、同じ保存正例candidate-v3で2ケース再合格。

```text
$ <isolated last-cases.py> <candidate-v2/soda>
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/workspace-management-primary/last-cases.py", line 8, in <module>
    last_case(binary,root/'last',log/'last')
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_workspace_management.py", line 339, in last_case
    assert 'Last workspace: TUI will exit' in screen['lines'][3]
           ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
AssertionError
```

証明: evidence/negative-last-message.json。2ケースは既存10の内数で件数は163のまま。コミット済み修正の別worktree smokeを再実行してからtestを再承認する。

## 修正後の正式起動確認

コミット30c5ae10の別worktreeと凍結v6の1121ファイルを一致確認し、固定candidate-v3で全新規10経路が合格した。元configは実cmp0・SHA/mode一致で復元。旧候補v2からの製品差分は終了予告文言だけのため、既存回帰27・Rust126は先の合格結果を再利用する。最終163 unique、失敗0、skip0、再実行は加算しない。

```text
$ ./scripts/aidev smoke
smoke: 20261129-native-tui-workspace-management
$ cd /workspaces/sodashiitsu-rust-smoke-workspace-management && ./scripts/smoke --tui-workspace-management
READY initial pane_ack request {'pane_id': 'f254d061-42ba-45ae-a3d8-6bbe625df76f', 'run_id': '18c358ca-3f49-435c-9948-850e3dfb8725', 'sequence': '1'}
READY raw PTY fence received GIT_READY_191fc3ad5f2b409eb1d449e11a9bfc7b baseline bytes 42
READY initial pane_ack request {'pane_id': '2dcdb080-608f-4d90-85f2-5715a8ae44f9', 'run_id': '7c60f1aa-ffae-4d98-bef5-71344bf0968d', 'sequence': '1'}
READY raw PTY fence received GIT_READY_84529b70abef425785553c83eec979a7 baseline bytes 42
READY initial pane_ack request {'pane_id': 'fffca2de-0e77-4ae4-a6b8-1d0d3ca82e77', 'run_id': '3fc76708-c922-419a-bb94-73df87b6effe', 'sequence': '1'}
READY raw PTY fence received GIT_READY_5eac2a3e35c14061ac42c40ab57afd9e baseline bytes 42
READY initial pane_ack request {'pane_id': 'cadd622d-3fd8-4af5-8e0b-4827868a251c', 'run_id': 'e6825464-c616-447b-bfae-a6c11d38fb66', 'sequence': '1'}
READY raw PTY fence received GIT_READY_a16d1f06bcfe46969bc2c3a7cd3eceeb baseline bytes 42
READY initial pane_ack request {'pane_id': '096d056e-8d9b-46a3-a447-402b083712eb', 'run_id': 'c090592e-05cf-4962-b02e-461dc1c79f29', 'sequence': '1'}
READY raw PTY fence received GIT_READY_5691afe35a31492a861b3fd2418980ae baseline bytes 42
READY initial pane_ack request {'pane_id': 'e5aa0bca-f92f-4858-a644-67009b92455f', 'run_id': '96810e24-292d-4fac-9fe7-e24b666e4e4c', 'sequence': '1'}
READY raw PTY fence received GIT_READY_9d640eae1daf42bd8f9fac7db3305c63 baseline bytes 42
ok workspace management: 10 named scenarios completed
smoke: pass (exit 0)
```
