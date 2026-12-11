# タスク — 追加エンジンの会話・利用状況・アカウント利用枠の正式受入（T8.08）

## 実装方針
[requirements.md](requirements.md) と [design.md](design.md) に従い、既存実装の単体・契約試験を実行し、固定 release バイナリー（`soda`/`sodactl`）による隔離正式 smoke `scripts/smoke_additional_agents.py` を整備・実行したうえで、`T8.08` の進捗台帳を同期する。

## 作業順序と依存関係
T1 → T2 → T3 の順に実施し、段階ごとに検証してコミット・push する。

## タスク

- [x] T1: 追加エンジン会話・利用状況・アカウント利用枠の単体・契約試験を実行する
      対象: `crates/agent-usage/src/{agy,muse,grok,cursor,cursor_child,codex_accounts,provider_child_usage,child_usage}.rs`、`crates/protocol/src/{agent_usage_accounts,agent_history,child_usage,child_transcript}.rs`、`crates/server/src/runtime/panes/tests/agent_conversation_ws.rs`、`crates/sodactl/src/statusline_run.rs`、`web/tests/{agent-conversation,agent-usage,agent-usage-accounts,child-usage,codex-children}.test.ts`
      依存: なし
      AC: AC1, AC2, AC3
      検証: `cargo test --release --locked -p sodashitsu-agent-usage`、`cargo test --release --locked -p sodashitsu-protocol --features json`、`cargo test --release --locked -p sodactl --test statusline_run`、Web 契約単体試験、および `sodashitsu-server --lib` の対象契約試験（`grok_child_displayed_birth_and_formal_history_are_distinct`・`cursor_child_formal_history_and_saved_context`・`agent_usage_accounts` 関連、または直近 `20261205-native-web-design-parity` 以降の無変更確認＋再実行）が全 PASS することを確認する。

- [x] T2: 固定 release バイナリーによる隔離正式 smoke `scripts/smoke_additional_agents.py` を整備・登録する
      対象: `scripts/smoke_additional_agents.py`（新規）、`.aidev/config.yml`、`crates/server/src/runtime/ws/{history.rs,conversation.rs}`
      依存: T1
      AC: AC1, AC2, AC3, AC4
      検証: 隔離 `0700` 環境で固定 release `soda`/`sodactl` を起動し、WS `agent_sessions`/`agent_conversation`/`agent_usage`/`agent_usage_accounts`、`sodactl agent usage`、`sodactl statusline-run` の正常系・空環境非捏造・未知フィールド拒否・run 変更拒否・未認証拒否を確認する。`.aidev/config.yml` 登録後、`cross` 独立点検を通して `./scripts/aidev smoke` を実行する。

- [x] T3: 進捗台帳（`progress.json` / `progress.md` / 親台帳）を `T8.08` 6/6 完全受入へ同期する
      対象: `docs/migration/progress.json`、`docs/migration/progress.md`、`.aidev/works/20261115-native-sodashitsu/tasks.md`
      依存: T2
      AC: AC5
      検証: `T8.08.other-conversations`・`T8.08.other-usage`・`T8.08.account-quota` を `accepted` に更新し、`docs/migration/progress.md` と親台帳を同期したうえで、`python3 scripts/migration-progress.py --check`（および `--previous` による前回 JSON 比較）と `./scripts/aidev verify --strict` が PASS することを確認する。
