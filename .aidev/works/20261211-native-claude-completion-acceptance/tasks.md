# タスク分解: Claude Code 完了通知・run 交代境界の正式受入（T8.17.claude-completion）

## タスク
- [x] T1: `sodactl --test agent_hook` 結合試験の再確認
      AC: AC1
      検証: `umask 077 && CARGO_BUILD_JOBS=2 cargo test --release --locked -p sodactl --test agent_hook` の全 5 試験 PASS を `test-result.md` へ記録する。
- [x] T2: 実 PTY スモーク `scripts/smoke_claude_completion.py` 作成・実行と `.aidev/config.yml` 登録
      AC: AC2, AC3, AC4
      検証: 隔離 `0700` 環境で固定 release `soda` / `sodactl` と実 PTY を使い、(1) 未認証 WS HTTP `401` 拒否、(2) `SessionStart`→`UserPromptSubmit` 確立後の不正 `Stop` 2 種（`prompt_id` 欠落・`stop_hook_active` 欠落）の非生成、(3) 有効 `Stop` による完了行配信（`kind == "completed"`・`pane_id`・`run1`・`id`）と別 WS 再接続での同一 `id` 履歴保持、(4) ペイン停止／再起動による `run1`/`run2` 分離を確認し、`.aidev/config.yml` へ登録して `./scripts/aidev smoke`（12/12 本）全通過を確認する。
- [x] T3: 進捗台帳・親台帳の同期と `cross` 点検
      AC: AC5
      検証: `docs/migration/progress.json`（`T8.17.claude-completion` → `accepted`、`evidence`・`progressNote` 更新、ベースライン定義不変）・`docs/migration/progress.md`・親台帳 `.aidev/works/20261115-native-sodashitsu/tasks.md` を同期し、`python3 scripts/migration-progress.py --check --previous /tmp/progress-prev.json` 通過と独立 `cross` taskcheck を確認する。

## 変更箇所と検証の対応
| 変更箇所 | 壊れ得る利用操作 | 確認する試験 |
| --- | --- | --- |
| `crates/server/src/runtime/panes/hub.rs` | Claude/Codex 完了通知（`CompletionScope` / `begin_completed`）・自動要約ゲート | `sodashitsu-server` `completion` 単体 29/29 PASS、`python3 scripts/smoke_claude_completion.py` |
| `scripts/smoke_claude_completion.py`・`.aidev/config.yml` | Claude 完了通知・履歴保持・run 交代分離・全スモーク実行 | `python3 scripts/smoke_claude_completion.py`、`./scripts/aidev smoke` |
| `docs/migration/progress.{json,md}`・親台帳 | 進捗集計・ベースライン定義整合 | `python3 scripts/migration-progress.py --check --previous /tmp/progress-prev.json` |
