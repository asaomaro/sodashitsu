# 判断ログ（autonomous）: 追加エンジンの会話・利用状況・アカウント利用枠の正式受入（T8.08）

## D1: 正式受入の範囲と既存実装の活用
- 判断: `T8.08` の未受入 3 段階（`other-conversations` / `other-usage` / `account-quota`）は、直近 `20261205-native-web-design-parity` 時点で Rust server/protocol/agent-usage/CLI/Web の実装・単体試験が揃っているため、新規の互換層や製品コード追加を行わず、契約単体再確認 + 隔離 release バイナリー実起動スモーク（`scripts/smoke_additional_agents.py`） + 進捗台帳同期で正式受入する。
- 根拠: `AGENTS.md`（既存の型・API・試験・fixture を再利用し、未変更領域の過剰変更や新基盤追加を避ける）。

## D2: 実外部サービス・残差の扱い
- 判断: 実ベンダー外部サービス／実 LLM CLI へのネットワーク通信、Bob Shell（前面検出のみ対象）、実 OpenSSH 遠隔経路、Windows/macOS 実機、および sandbox overlayfs 上で 5s テストヘルパ上限に達した 300 ファイル fixture 試験（`resume_uses_the_same_bounded_candidates_as_a_partial_catalogue`）は `test-result.md` の「未検証の穴」に明記し、過大主張しない。
- 根拠: `AGENTS.md`（未検証・未測定を受入済みとして過大記載しない）。

## D3: 進捗台帳のベースライン維持
- 判断: `docs/migration/progress.json` はベースライン定義（`note`・`legacyStatus`・`weight`）を変更せず、`status`・`evidence`・`progressNote` のみ更新して `scripts/migration-progress.py --check --previous` で検証する。
- 根拠: `AGENTS.md`（基準変更による再算定を実績増分としない）。
