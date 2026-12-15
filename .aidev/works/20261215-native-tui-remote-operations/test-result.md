# 検証記録: 選択 SSH 先での TUI/CLI 残る補助・管理機能とローカル専用境界（T9.04.remote）

- 対象 HEAD（T1+T2 実装時点）: `dff2e215af6e247190facdee36ac015e3b40b149`
- 対象バイナリ:
  - `target/release/soda` SHA-256: `271d35d6f9ba6c5b8b98dc00a5aae618f8d4dbeae41fba402c2aa23b303415f6`

## 1. 静的検査・単体試験（T1）
- `rustfmt --edition 2024 --check crates/tui/src/view/tab.rs crates/tui/src/view/tab/machine/ownership_tests.rs` → exit 0
- `CARGO_BUILD_JOBS=2 cargo test --release --locked -p sodashitsu-tui --lib remote` → exit 0（11 passed; 0 failed、`remote_local_work_and_graph_set_priority_notice_and_preserve_local_open` を含む）
- `CARGO_BUILD_JOBS=2 cargo build --release --locked -p sodashitsu-server --bin soda` → exit 0

## 2. 実 OpenSSH＋実 `soda` TUI＋実 `sodactl` E2E スモーク（T2）
- `python3 -m py_compile scripts/smoke_tui_remote_operations.py` → exit 0
- `timeout -k 5 180 /usr/bin/python3 scripts/smoke_tui_remote_operations.py` → exit 0（24s、R1 指摘修正後の再実行含む）
  - 出力: `{"ok": true, "cli_remote_reads_and_boundaries": true, "tui_remote_pty_ok": true, "tui_remote_scrollback_and_git_ok": true, "tui_remote_local_only_notices": ["S", "a", "F", "b", "H", "w", "O", "i", "N"], "tui_local_return_and_schedules_ok": true, "remote_run_id_preserved": true}`
  - 検証内容:
    1. 実 OpenSSH サーバー A → B ブリッジ上の `sodactl` 未認証（exit 3）・`machine list`・`state --machine`・`pane info/status --machine`・不明機器（`MachineNotFound`）
    2. 実 `soda` 通常 TUI の `Ctrl+B m` マシン切替（Machine→Workspace→Tab→Pane）とリモート B 実 PTY 実行（相対パスで `b_repo/b_marker_1.txt` のみ作成・`a_dir` 非汚染）
    3. 遠隔 `Ctrl+B [` スクロールバック（`COPY `・`Esc` 復帰）および `Ctrl+B G` リモート Git（B のコミット履歴 `init remote fixture`・`Esc` 復帰）
    4. 全 9 種のローカル専用ショートカット（`Ctrl+B S/a/F/b/H/w/O/i/N`）の明示優先通知（無音無視なし）および直後のリモート B 実 PTY 継続（`b_repo/b_marker_2.txt` のみ作成・`a_dir` 非汚染）
    5. `Ctrl+B m` によるローカル A 復帰・ローカル `Ctrl+B S` 予約画面・ローカル A 実 PTY 実行（`a_dir/a_marker_1.txt` のみ作成・`b_repo` 非汚染）
    6. `Ctrl+B q` 正常終了（exit 0）、リモート B 元ペインの同一 `run_id` 維持、`peer.close()` 後の `peer.errors == []`

## 3. 進捗台帳整合・標準スモーク（T3）
- `python3 scripts/migration-progress.py --check --previous <base-main-30e40972>` → exit 0
  - `OK: 受入重み 62.41/67 (93.1%）、完全受入 49/67 (73.1%)。行内訳: 完全 49、部分 18、未受入 0。段階: 受入済み 193/225 件（件数は参考値。重み率の分母は行数）`
- `env -u DISPLAY -u WAYLAND_DISPLAY ./scripts/aidev smoke` → exit 0（17/17 PASS, 4m38s）
