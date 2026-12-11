# レビュー記録: Claude Code 完了通知・run 交代境界の正式受入（T8.17.claude-completion）

## タスク点検ログ
- `cross` R1（独立 `research` サブエージェント）: `FINDINGS: 2`（must 0 / should 2）。(1) `requirements.md`/`design.md` の再起動後 `run1` 記述と `scripts/smoke_claude_completion.py` の実アサーション（アクティブ通知 inbox の失効・`run2` 非汚染）を統一、(2) `design.md` の方針文を `crates/server/src/runtime/panes/hub.rs` 修正（`decisions.md` D1）と `notice_id` へ整合。
- `cross` R2（同上）: `FINDINGS: 0`（両 `should` 解消確認済み）。

## 独立最終レビュー
- レビュアー: 独立 `research` サブエージェント（`T8.17 Fresh Final Reviewer`、fresh context）
- 判定: **APPROVE**（`FINDINGS: 1`、must 0 / should 0 / nit 1）
- 確認事項:
  - `crates/server/src/runtime/panes/hub.rs`（-37/+9）: Claude `CompletionScope` の `auto_update` 限定ゲート解除と `begin_completed` の `Kind::Codex | Kind::Claude` 拡張が最小・健全で、自動要約の `if !auto_enabled { return; }` と Codex 経路を壊していない（`rustfmt --edition 2024 --config skip_children=true --check` exit 0）。
  - `scripts/smoke_claude_completion.py`: 隔離 `0700`・`umask(0o077)`・`SODA_*` 除去で実状態や `/workspaces/sodashitsu` に触れず、未認証 WS 401・不正 `Stop` 2 種の非生成・有効 `Stop` の `kind == "completed"` + 再接続 `notice_id` 保持・ペイン停止/再起動の `run1`/`run2` 分離を実証。
  - AC1〜AC5・固定バイナリ SHA・負対照・`agent_hook` 5/5・`sodashitsu-server completion` 29/29・`./scripts/aidev smoke` 12/12 の証跡と `docs/migration/progress.{json,md}`（`57.33/67 = 85.6%`、`155/225`）・親台帳が整合。レガシー互換・初回移行コードの混入なし。
  - `[nit]`（非ブロッキング）: `tasks.md` T2 の検証説明文のみ `id` 表記（実装・`design.md`・`test-result.md` は `notice_id`）。
