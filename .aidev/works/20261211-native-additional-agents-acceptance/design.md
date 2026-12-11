# 設計 — 追加エンジンの会話・利用状況・アカウント利用枠の正式受入（T8.08）

## 概要
`20261205-native-web-design-parity` で実装済みの AGY・Muse・Grok・Cursor 会話本文／履歴・ペイン別利用状況、および Codex／Claude Code アカウント利用枠を、単体・契約試験と固定 release バイナリー（`soda`/`sodactl`）の隔離 smoke で正式に検証し、親台帳と `docs/migration/progress.{json,md}` の `T8.08` を 6/6 完全受入へ同期する。既存の実装コードに不具合が見つかった場合のみ最小修正を行う。

## 一次アンカー（既存実装と検証対象）
| 段階 | 既存実装アンカー | 検証手段 |
|---|---|---|
| `T8.08.other-conversations` | `crates/agent-usage/src/{agy,muse,grok,cursor,cursor_child}.rs`、`crates/agent-usage/src/source/{agy,muse,grok_cursor,conversation,history}.rs`、`crates/server/src/runtime/ws/history.rs`（`Method::AgentSessions`）、`crates/server/src/runtime/ws/conversation.rs`（`Method::AgentConversation`・`ChildTranscriptRead`） | `sodashitsu-agent-usage` 全単体（AGY/Muse/Grok/Cursor 会話・履歴・子履歴・fail-closed）、`sodashitsu-protocol --features json`、Web `agent-conversation`/`codex-children` 単体、および `scripts/smoke_additional_agents.py` の実 `soda` WS `agent_sessions`・`agent_conversation`（履歴一覧・本文・不正 ID・run 変更／対象切替時の旧データ拒否・未認証拒否） |
| `T8.08.other-usage` | `crates/agent-usage/src/{provider_child_usage,child_usage}.rs`、`crates/agent-usage/src/source/{agy_usage,muse_usage,grok_usage,provider_children,provider_selected}.rs`、`crates/server/src/runtime/agent_usage.rs`、`crates/server/src/runtime/ws/conversation.rs`（`Method::AgentUsage`・`ChildUsage*`） | `sodashitsu-agent-usage` 全単体（AGY/Muse/Grok/Cursor の数値・単位・未提供値・親子分離・追記）、Web `agent-usage`/`child-usage` 単体、既存 server libtest（`grok_child_displayed_birth_and_formal_history_are_distinct`・`cursor_child_formal_history_and_saved_context`）、および `scripts/smoke_additional_agents.py` の実 `soda`/`sodactl`（`sodactl agent usage`・WS `agent_usage` の正常応答／非エージェントペインでの非捏造・run 変更／不正 UUID 拒否） |
| `T8.08.account-quota` | `crates/agent-usage/src/codex_accounts.rs`、`crates/agent-usage/src/source/codex_accounts.rs`、`crates/server/src/runtime/agent_usage/accounts.rs`、`crates/server/src/runtime/ws/history.rs`（`Method::AgentUsageAccounts`）、`crates/sodactl/src/statusline_run.rs` | `sodashitsu-agent-usage` `codex_accounts`、`sodactl` `statusline_run`、Web `agent-usage-accounts` 単体、および `scripts/smoke_additional_agents.py` の実 `soda` WS `agent_usage_accounts`（空環境での非捏造・未知フィールド拒否・隔離 `CODEX_HOME` 配置後の取得＆キャッシュ応答・未認証拒否）＋ `sodactl statusline-run` 隔離実行（peer socket 経由の Claude quota 反映は `agent_conversation_ws` 契約単体で担保） |

## 正式 smoke 設計（`scripts/smoke_additional_agents.py`）
- 隔離 `0700` 一時ディレクトリ（私有 `HOME`/`XDG_*`/`CODEX_HOME`/`state-dir`、`SODA_*` 環境変数除去）で固定 release `soda serve --listen 127.0.0.1:0` を起動する。
- **会話・履歴経路（AC1）**: 通常ログイン済み WS（`/api/v1/ws`）で `agent_sessions`（一覧・検索）および `agent_conversation` を呼び出し、隔離フィクスチャの履歴取得、不正 ID／未対応値の fail-closed 拒否、ペイン run 交代後の旧 run ID 指定拒否、および未認証 WS の拒否を確認する。子履歴・4 エンジン詳細パースは `sodashitsu-agent-usage` 全単体と既存 server libtest で担保する。
- **ペイン別利用状況経路（AC2）**: ワークスペース／ペインを作成し、`sodactl agent usage` と WS `agent_usage` で非エージェントペインの未提供値（非捏造）・不正 UUID 拒否・run 変更時の `AgentRunChanged` 拒否を確認する。4 エンジンのトークン数・費用・モデル・親子分離・追記は `sodashitsu-agent-usage` 全単体・Web 単体・既存 server libtest で担保する。
- **アカウント利用枠経路（AC3）**: 通常ログイン済み WS で `agent_usage_accounts` を呼び出し、(1) 空環境で未取得を捏造しないこと、(2) `{"path":"/not-allowed"}` 等の未知フィールドを拒否すること、(3) 隔離 `CODEX_HOME` に有効な Codex セッション／認証フィクスチャ配置後の再取得・キャッシュ応答が正常に返ること、(4) `sodactl statusline-run` が隔離入力で安全に完了すること、(5) 未認証 WS/HTTP が拒否されることを検証する。
- **設定登録（AC4）**: `.aidev/config.yml` の `smokeCommands` に `python3 scripts/smoke_additional_agents.py` を追加し、`./scripts/aidev smoke` および `./scripts/aidev verify --strict` で全 5 本を通す。

## 受け入れ基準との対応
- AC1: `sodashitsu-agent-usage`・`sodashitsu-protocol`・Web 契約単体 ＋ `scripts/smoke_additional_agents.py` の `agent_sessions`/`agent_conversation`・run 変更失効・未認証拒否検証。
- AC2: `sodashitsu-agent-usage`・Web `agent-usage`/`child-usage` 単体 ＋ `scripts/smoke_additional_agents.py` の `sodactl agent usage`/WS `agent_usage` 非捏造・run 変更拒否検証。
- AC3: `codex_accounts`・`statusline_run`・Web `agent-usage-accounts` 単体 ＋ `scripts/smoke_additional_agents.py` の `agent_usage_accounts`（空／Codex フィクスチャ取得・キャッシュ／未知フィールド拒否／未認証拒否）＋ `sodactl statusline-run` 検証。
- AC4: `.aidev/config.yml` 登録と `./scripts/aidev smoke`・`./scripts/aidev verify --strict`。
- AC5: `docs/migration/progress.json`（`T8.08` 3 段階を `accepted` 化）・`docs/migration/progress.md` 再生成・親台帳更新・`python3 scripts/migration-progress.py --check`。
