# レビュー記録: 他の対象エンジンと別機器での分岐（T8.18.other-forks）

## 独立最終レビュー R1
- 担当: 独立 `research` サブエージェント（`64e70701-53b1-4334-b5f4-9285969a69b0`）
- 対象: `git diff 785ab174`（`web/dist` を除く）、Server 7 ファイル、Web 6 ファイル、`scripts/smoke_other_forks.py`、進捗台帳
- 結果: `FINDINGS: 1`（MUST 0, SHOULD 1, NIT 2）
  - **SHOULD-1**: `State::create_fork_child` が `belongs_to`＋ロール非依存の `publish_with_attachment` だけで、設計 §2.2 の対称条件（actor なしなら通常ローカル、actor ありならその actor が所有する TerminalClient ブリッジ）を検査していなかった。
  - NIT-1: リポジトリ直下の未追跡 `node_modules/`（ステージしない）。
  - NIT-2: 最初の知らせのログ照合が親セッションのログも対象にしていた。
  - 認可・`WeakActor` フェンス、`AgentUsage*` のローカル専用、名前予約のローカル専用、Web の接続世代固定・リモート起動経路、E2E の実体性、台帳整合は確認済み。
- 対応: `ConnectionGrant::is_terminal_authorized_for` を追加して `create_fork_child` で併用（SHOULD-1）、子ログに限定（NIT-2）、`node_modules/` はステージ対象外（NIT-1）。`soda` 再ビルド（`93f99eb3…`）後に `smoke_other_forks.py` 全項目通過。

## 独立最終再レビュー R2
- 担当: 独立 `research` サブエージェント（`47bf6d32-31cb-43d3-8ba7-4e37b6209cde`）
- 対象: 修正差分（`lifecycle.rs`, `fork_child.rs`, `smoke_other_forks.py`）と `bridge/realm.rs` の `owns_terminal_session` / `current`
- 結果: `FINDINGS: 0`（SHOULD-1・NIT-2 解消、ローカル fork の退行なし、可視性・cfg 整合）
