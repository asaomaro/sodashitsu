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
