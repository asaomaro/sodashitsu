# 仕様設計: Claude Code 完了通知・run 交代境界の正式受入（T8.17.claude-completion）

## 方針
既存の `sodactl agent report-hook --engine claude` および `sodashitsu-server` の `notification_inbox_subscribe` 経路について、実 PTY スモークの負対照で確認された `crates/server/src/runtime/panes/hub.rs` の Claude 完了通知ゲート欠損（`CompletionScope` の `auto_update` 限定・`begin_completed` の `Kind::Codex` 限定）を修正し（詳細は `decisions.md` D1）、`sodactl --test agent_hook`・`sodashitsu-server` `completion` 単体試験・隔離 release バイナリー実 PTY スモーク `scripts/smoke_claude_completion.py` で AC1〜AC5 を検証し、進捗台帳を同期する。

## AC ごとの検証設計

### AC1: `sodactl` Claude フック結合試験
- `umask 077 && CARGO_BUILD_JOBS=2 cargo test --release --locked -p sodactl --test agent_hook` を実行し、全 5 試験 PASS（0 failed）を確認する。

### AC2: 実 PTY Claude 完了通知・入力待ち分離・履歴保持（`scripts/smoke_claude_completion.py`）
- 隔離 `0700` 一時ディレクトリ（`umask(0o077)`・`SODA_*` 除去）で固定 release `target/release/soda`・`target/release/sodactl` を起動し、`sodactl workspace create` で実 PTY ペインを作成する。
- `GET /api/v1/panes/{pane_id}/status` で現在の `run_id`（`run1`）を取得し、管理 WS（`/api/v1/ws`）で `notification_inbox_subscribe` を購読する。
- 実 PTY ペイン内へコマンドを投入し、`sodactl agent report-hook --engine claude` へ以下を順に送信する:
  1. `{"hook_event_name":"SessionStart","session_id":"claude-smoke-sess","source":"startup"}`
  2. `{"hook_event_name":"UserPromptSubmit","session_id":"claude-smoke-sess","prompt_id":"<UUID>"}`
  3. `{"hook_event_name":"Stop","session_id":"claude-smoke-sess","prompt_id":"<UUID>","stop_hook_active":false}`
- `notification_inbox_subscribe` 上で当該 `pane_id`・`run1` に紐付く完了行（`kind` が `"waiting"` ではなく完了種別 `"completed"` かつ `pane_id == pane_id`・`run_id == run1`・`notice_id` が非空文字列）が配信されることを確認する。
- 管理 WS を一度閉じて別 WS 接続で再度 `notification_inbox_subscribe` を購読し、同一 `notice_id`・`pane_id`・`run1` を持つ完了行が保持・返却されることを確認する。

### AC3: 不正 Stop 非生成・未認証 WS 拒否・run 交代分離（`scripts/smoke_claude_completion.py`）
- 未認証 WS アップグレード（不正セッション Cookie）が HTTP `401` で拒否されることを確認する。
- `SessionStart` および `UserPromptSubmit`（UUID `prompt_id`）の確立後かつ有効な `Stop` 送信前に、(1) `prompt_id` 欠落 `Stop`（`{"hook_event_name":"Stop","session_id":"claude-smoke-sess","stop_hook_active":false}`）および (2) `stop_hook_active` 欠落 `Stop`（`{"hook_event_name":"Stop","session_id":"claude-smoke-sess","prompt_id":"<UUID>"}`）をペイン内から `report-hook` へ送り、いずれも完了行が生成されない（0 件のまま）ことを確認する。
- 完了通知確認後、ペインを停止（`POST /api/v1/panes/{pane_id}/stop`）→再起動（`POST /api/v1/panes/{pane_id}/start`）して新しい `run_id`（`run2 != run1`）を発行し、再購読時に旧 `run1` の完了行が退避・失効し、当該ペインの `run2` へ偽の完了行が混入しないこと（当該 `pane_id` のアクティブ行 0 件）を確認する。

### AC4: スモーク登録
- `.aidev/config.yml` の `smokeCommands` へ `python3 scripts/smoke_claude_completion.py` を追加し、`./scripts/aidev smoke`（12/12 本）全通過を確認する。

### AC5: 進捗台帳同期
- `docs/migration/progress.json` の `T8.17.claude-completion` を `status: "accepted"` へ更新（ベースライン `note`・`legacyStatus`・`weight` 不変更、`evidence`・`progressNote` 更新）、`docs/migration/progress.md` 再生成、親台帳 `.aidev/works/20261115-native-sodashitsu/tasks.md` の `T8.17` 行更新、`python3 scripts/migration-progress.py --check --previous /tmp/progress-prev.json` 通過を確認する。

## 受け入れ基準との対応
- AC1: `cargo test --release --locked -p sodactl --test agent_hook` 全通過。
- AC2: `scripts/smoke_claude_completion.py` による実 PTY Claude `SessionStart`→`UserPromptSubmit`→`Stop` 完了通知配信・入力待ち区別・再接続履歴保持確認。
- AC3: `scripts/smoke_claude_completion.py` による未認証 WS HTTP `401` 拒否・不正 `Stop` 非生成・ペイン停止／再起動による `run1`/`run2` 分離確認。
- AC4: `.aidev/config.yml` 登録と `./scripts/aidev smoke`（12/12 本）全通過。
- AC5: `docs/migration/progress.{json,md}`・親台帳同期および `migration-progress.py --check --previous` 通過。
