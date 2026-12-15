# 要件定義: 選択 SSH 先での TUI/CLI 残る補助・管理機能とローカル専用境界（T9.04.remote）

## 目的
`T9.04`（端末版・CLI の管理・補助機能）の Linux/WSL 残りマイルストーン `T9.04.remote`（「選択 SSH 先の残る補助・管理機能を使う」）について、登録 SSH 先へ切り替えた実 TUI・実 `sodactl` の提供範囲とローカル専用境界の無反応バグ・文書矛盾を解消し、実 OpenSSH 上で E2E 検証して受入する。

## 対象範囲
- マイルストーン: `T9.04.remote`（`docs/migration/progress.json`、重み `1/12`）
- 対象経路: 実 `soda serve` A → system OpenSSH（`/usr/bin/ssh`）→ `soda bridge` → 実 `soda serve` B、実 `sodactl` CLI、実 `soda` 通常 TUI（外側 PTY）

## 受入基準
- [ ] AC1: TUI リモート境界の無反応バグ修正と文書整合 — `crates/tui/src/view/tab.rs` の `LocalWork`（`Ctrl+B b`）および `Graph`（`Ctrl+B a`）がリモート機器選択時に無反応にならず明示的な優先通知（`"Work binding unavailable on remote machine"` / `"Graph unavailable on remote machine"`）を表示すること。また `docs/tui.md` の `Ctrl+B Shift+O` 記述矛盾を修正し、SSH 接続先での TUI/CLI 提供範囲とローカル専用境界を明記すること。
- [ ] AC2: 実 OpenSSH＋実 `soda` TUI＋実 `sodactl` E2E 検証 — `scripts/smoke_tui_remote_operations.py` により、① `sodactl` の遠隔読取り（`machine list`, `state --machine`, `pane info/status --machine`・未知機器エラー・未認証 exit 3）、② `soda` TUI の `Ctrl+B m` による別機器 B 切替と実 B PTY 入力（B 上マーカー書き出し・A ローカル非汚染）、③ 同一セッション内での遠隔補助機能（`Ctrl+B [` スクロールバック閲覧・`Esc` 復帰、`Ctrl+B G` 遠隔 Git 閲覧・`Esc` 復帰）、④ リモート選択中の全ローカル専用ショートカット（`Ctrl+B S/F/H/a/b/w/i/O/N`）が優先通知を表示し無反応・クラッシュせず直後も実 B PTY 入力が継続すること、⑤ `Ctrl+B m` によるローカル A 復帰とローカル予約画面（`Ctrl+B S`）表示、⑥ `Ctrl+B q` 正常終了（exit 0・B PTY `run_id` 維持・残存 SSH / `soda bridge` プロセス 0）を検証すること。
- [ ] AC3: 台帳・回帰・独立レビュー — `T9.04.remote` を `accepted` に同期し、`migration-progress.py --check --previous`、`aidev smoke`（17/17）、独立最終レビュー（`FINDINGS: 0`）、`aidev verify --strict` を通す。
