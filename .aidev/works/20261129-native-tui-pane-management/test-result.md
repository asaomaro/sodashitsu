# テスト結果: 通常TUIの個別ペイン管理

## 状態

T1をsource-freeze-t1-v1（1264 Rust/buildファイル）で検証し、関連30 uniqueが合格、失敗/ignored0。T1独立taskcheck R1は指摘0件。T1負対照は意図した失敗と復元後の同一正例の再合格まで完了。T2/T3、cross/fresh final、別worktree smokeは未完了。証跡は `.git/aidev-notification-fixtures/pane-management-primary/`。

## 実行したもの

- `cargo fmt -- --check`: pass。

## 失敗の証跡

検証開始時点ではまだ失敗を観測していない。

## 起動確認（smoke）

未実施。

## 未検証の穴

T1の30件は合格。app/view保護は純粋planであり、実際にappを起動した終了E2Eとは扱わない。親workspace消失時の有効/blocked/stale Return、停止・権限失効と切断継続は実private/actor試験で補完済み。T2/T3の実行、別worktree smoke、cross/fresh finalは未実施。停止後Busy等の全物理障害注入まで検証済みとはしない。

## T1初回の実行

- `cargo test --release --locked -p sodashitsu-domain --test operations`: 8 passed / 0 failed / 0 ignored（domain-positive-v1.log/json）。新private経路やUIの合格を意味しない。

- protocol-build-v1: releaseビルド合格。保存した同じ `positive-t1-v1/protocol-tests local_tui::tests:: --test-threads=1`: 6 passed / 0 failed / 0 ignored（protocol-positive-v1.log/json）。必須nullable・Verifyの余分なfocus・既存ワイヤーを含む。現時点14 unique、サーバー試験はビルド中。

- server-build-v1: releaseビルド合格。保存した同一server-testsで private bridge11、pane proof/保護4、共有の適用後分類1が合格（server-positive-v1-bridge/proof/classification.log/json）。合計は8+6+11+4+1=30 unique。

## T1の実負対照と復元

observed hashから生存slot/run情報だけを除き、同じrelease targetで実際に再ビルドした。元と同じpane UUIDの背景run再起動が検出されず、以下の意図したassertが失敗した。実cmp0・SHA/mode一致で元ソースに復元し、保存済みの同じ正例server-testsで同じ実private経路が再合格した。再実行は件数へ加算しない。

```text
$ <isolated negative server-tests> private_pane_flow_preserves_original_surviving_run --test-threads=1

running 1 test
test runtime::bridge::local_tui::tests::pane_management::private_pane_flow_preserves_original_surviving_run ... FAILED

failures:

---- runtime::bridge::local_tui::tests::pane_management::private_pane_flow_preserves_original_surviving_run stdout ----

thread 'runtime::bridge::local_tui::tests::pane_management::private_pane_flow_preserves_original_surviving_run' (3) panicked at crates/server/src/runtime/bridge/local_tui/tests/pane_management.rs:247:5:
surviving run change invalidates witness
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    runtime::bridge::local_tui::tests::pane_management::private_pane_flow_preserves_original_surviving_run

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 1459 filtered out; finished in 0.46s

```

[T1証明](evidence/t1-verification.json) / [復元証明](evidence/negative-survivor.json)。負対照はコンパイル成功0・実テスト失敗101であり、コンパイルエラーを合格根拠にしていない。
