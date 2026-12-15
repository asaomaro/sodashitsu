# 独立最終レビュー: 選択 SSH 先での TUI/CLI 残る補助・管理機能とローカル専用境界（T9.04.remote）

## R1（fresh Independent Final Reviewer `3d98d43e-cb90-4e2c-8ca4-65951cf26841`）
- **AC1**: `crates/tui/src/view/tab.rs` の `LocalWork`/`Graph` リモート優先通知、単体試験、`docs/tui.md` の整合を確認。
- **AC2**: `scripts/smoke_tui_remote_operations.py` に対し SHOULD-1（マーカーを共有 `root` ではなく各ペインの cwd 相対で書き出して `b_repo` / `a_dir` 間の非汚染を明示検証すること）および NIT-1/NIT-2（`docs/tui.md` の見出し位置、スクロールバック終了 `Esc`、`peer.close()` 後の `peer.errors` 再確認）を指摘。
- **AC3**: `progress.json` / `progress.md` / 親 `tasks.md` の整合と旧互換コード混入なしを確認。
- **判定**: `FINDINGS: 1`（SHOULD 1）

## R2（fresh Independent Final R2 Re-Reviewer `1a3ca419-45b9-4bb4-af25-aa6aadf22055`）
- **SHOULD-1 解消**: `b_marker_1.txt` / `b_marker_2.txt` を `b_repo` 相対書き出し＋`a_dir` 不在検証、`a_marker_1.txt` を `a_dir` 相対書き出し＋`b_repo` 不在検証へ修正し、再実行 PASS（24s, exit 0）を確認。
- **NIT-1 / NIT-2 解消**: `docs/tui.md` の見出し位置移動、スクロールバック `Esc` 復帰、`peer.close()` 後の `assert not peer.errors` 追加を確認。
- **判定**: `FINDINGS: 0`（PASS）
