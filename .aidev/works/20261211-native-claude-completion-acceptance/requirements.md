# 要件定義: Claude Code 完了通知・run 交代境界の正式受入（T8.17.claude-completion）

## 目的
`docs/migration/progress.json` の未受入段階 `T8.17.claude-completion`（Claude Codeの完了を受け取る）について、入力待ち（`Notification` / `idle_prompt`）とは別に、実ペイン内の公式フック（`SessionStart` → `UserPromptSubmit` → `Stop`）を通じた Claude Code の完了通知の受信・履歴保持・対象 `pane_id`/`run_id` 束縛・run 交代境界および未認証拒否を、契約単体試験と固定 release バイナリー実起動スモークで検証し正式受入する。

## スコープ
- 対象:
  1. `sodactl` クレートの Claude フック抽出・サイズ境界単体／結合試験（`cargo test --release --locked -p sodactl --test agent_hook`）の再確認。
  2. 固定 release バイナリー（`target/release/soda`・`target/release/sodactl`）による隔離環境（`0700`・`umask 077`・`SODA_*` 除去）での実 PTY スモーク `scripts/smoke_claude_completion.py` の作成と `.aidev/config.yml` `smokeCommands` 登録:
     - 実 PTY ペイン内から `sodactl agent report-hook --engine claude` へ `SessionStart` → `UserPromptSubmit`（UUID `prompt_id`）→ `Stop`（`stop_hook_active: false`）を送信し、管理 WS `notification_inbox_subscribe` 上で Claude 完了通知（`waiting` とは別種別の完了行）が当該 `pane_id`・`run_id` に紐付いて観測され、別 WS 接続での再購読（履歴取得）でも同一完了行が保持されていること。
     - `prompt_id` 欠落や `stop_hook_active` 欠落の不正 `Stop` 入力が偽の完了通知を作らず（fail-closed）、未認証 WS 接続が HTTP `401` で拒否されること。
     - 同一ペインのプロセス停止→再起動で `run_id` が交代した際、旧 `run_id` と新 `run_id` が混同されず、旧 `run_id` のアクティブ完了行が退避・失効し新 `run_id` を汚染しないこと。
  3. `docs/migration/progress.json`（`T8.17.claude-completion` → `accepted`、`evidence`・`progressNote` 更新、ベースライン定義不変）・`docs/migration/progress.md`・親台帳 `.aidev/works/20261115-native-sodashitsu/tasks.md` の同期。
- 非対象（残差として明記）:
  - 既定共有デーモン構成での Codex 完了（`T8.17.default-codex`）、遠隔機器の完了（`T8.17.remote-completion`）、追加通知配信先（`T8.17.additional-delivery`）は別段階として `remaining` を維持する。
  - 実 Claude Code 外部 LLM API 通信自体は非対象（隔離ペイン内の公式フックアダプター経路を検証）。

## 受け入れ基準
- [x] AC1: `umask 077 && cargo test --release --locked -p sodactl --test agent_hook` が全通過している。
- [x] AC2: 隔離 release `soda` / `sodactl` と実 PTY（`scripts/smoke_claude_completion.py`）で、Claude 公式フック（`SessionStart` → `UserPromptSubmit` → `Stop`）により入力待ちと区別された完了通知が `notification_inbox_subscribe` へ現在の `pane_id`・`run_id` 付きで配信され、再接続購読でも同一完了行が履歴保持されていることを確認できる。
- [x] AC3: `scripts/smoke_claude_completion.py` で、不正 `Stop` フック入力が偽の完了通知を生成せず、未認証 WS 接続が HTTP `401` で拒否され、ペインの停止・再起動による `run_id` 交代後に旧 `run_id` の完了行が新 `run_id` を汚染せず分離されることを確認できる。
- [x] AC4: `scripts/smoke_claude_completion.py` を `.aidev/config.yml` `smokeCommands` に登録し `./scripts/aidev smoke`（12/12 本）が全通過する。
- [x] AC5: `docs/migration/progress.json`（`T8.17.claude-completion` → `accepted`、`evidence`・`progressNote` 更新、ベースライン定義不変）・`docs/migration/progress.md`・親台帳 `.aidev/works/20261115-native-sodashitsu/tasks.md` を同期し、`python3 scripts/migration-progress.py --check --previous <前回progress.json>` を通過する。
