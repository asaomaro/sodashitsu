# 要件定義 — 追加エンジンの会話・利用状況・アカウント利用枠の正式受入（T8.08）

## 目的 / ゴール
親台帳 [tasks.md](../20261115-native-sodashitsu/tasks.md#L192) および [progress.json](../../../docs/migration/progress.json) の `T8.08`（追加エンジンの検出・会話・利用状況、アカウントの利用枠）に残っている 3 段階（`T8.08.other-conversations`・`T8.08.other-usage`・`T8.08.account-quota`）について、`20261205-native-web-design-parity` で実装済みの AGY・Muse・Grok・Cursor の会話本文／履歴、ペイン別利用状況、および Codex／Claude Code のアカウント利用枠を、隔離フィクスチャと固定 release バイナリーによる単体・結合・正式 smoke で検証し、`T8.08` を完全受入（6/6）へ進める。

## 対象範囲
- **追加エンジンの会話**（`T8.08.other-conversations`）: AGY・Muse・Grok・Cursor の現在会話・履歴読取り、不正／欠損入力の fail-closed、対象切替・run 変更時の旧データ失効。
- **追加エンジンのペイン別利用状況**（`T8.08.other-usage`）: AGY・Muse・Grok・Cursor の数値・単位・未提供値（`null`/unavailable）の正確な投影、親子利用量の分離、追記反映。
- **アカウント別の利用枠**（`T8.08.account-quota`）: Codex のローカルアカウント利用枠取得と、Claude Code の statusline peer 報告（`sodactl statusline-run`）・通常 WS `agent_usage_accounts` による取得・キャッシュ・認証境界。

## 非対象（明示的な残差）
- **Bob Shell**: `T8.08.detection` の 6 種のうち Bob Shell は前面検出のみ対象であり、会話本文・利用状況の提供対象外（未対応として非捏造）。
- **実ベンダー外部サービス／実 LLM CLI**: 外部ネットワーク通信や実課金アカウントでの自然発火は行わず、隔離フィクスチャで契約と実行経路を検証する。
- **実 OpenSSH 遠隔経路・Windows / macOS 実機**: Linux ローカル隔離環境が本 work の受入範囲。UI 表示は `20261205-native-web-design-parity` の採用 Vue 接続＋Web 契約単体試験で担保し、本 work の正式 smoke は固定 release `soda`/`sodactl` の通常 HTTP/WS 契約を検証する。

## 受け入れ基準
- [ ] AC1: AGY・Muse・Grok・Cursor の会話本文・履歴・子履歴の読取り、fail-closed 境界、および対象切替／run 変更時の旧データ失効が、`sodashitsu-agent-usage`・`sodashitsu-protocol`・Web 契約単体試験および固定 release `soda` を用いた隔離 smoke で PASS すること。
- [ ] AC2: AGY・Muse・Grok・Cursor のペイン別利用状況（トークン数・費用・モデル・未提供値の明示区別、親子利用量の分離、追記反映）が、対象単体試験および固定 release `soda` を用いた隔離 smoke で PASS すること。
- [ ] AC3: Codex アカウント利用枠および Claude Code statusline peer 報告による `agent_usage_accounts` 応答（正常取得・キャッシュ更新・未取得の非捏造・認証拒否）が、対象単体試験および固定 release `soda`/`sodactl` を用いた隔離 smoke で PASS すること。
- [ ] AC4: 再実行可能な正式 smoke スクリプト（`scripts/smoke_additional_agents.py`）が `.aidev/config.yml` の `smokeCommands` に登録され、`./scripts/aidev smoke` および `./scripts/aidev verify --strict` を通過すること。
- [ ] AC5: 検証結果に基づき `docs/migration/progress.json`（`T8.08` 6/6）・`docs/migration/progress.md`・親台帳 `.aidev/works/20261115-native-sodashitsu/tasks.md` を同期し、`python3 scripts/migration-progress.py --check` が PASS すること。
