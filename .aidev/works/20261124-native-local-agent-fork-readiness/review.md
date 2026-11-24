# 独立レビュー · 分岐先の起動状況

## 初回

- [must] 暫定staleで通常観測がトラッカーを無効化すると、同一のClaudeでも次の採取に別UUIDが付く。準備監視は検知済みのUUIDと比較し、確認入力から待機に進む途中でも `agent_changed` で終了し得る。根拠は `crates/server/src/runtime/panes/owner/observation.rs` の `finish` と `agent_fork/readiness/progress.rs` の既知ID比較。 [conv:-]
- [should] 起動元の管理接続を閉じても、バックグラウンドの通常観測が `verify_session` を通り認証の最終利用時刻を延長する。根拠は `agent_fork/readiness.rs` の `observe`、 `runtime/agents/binding.rs` の `check`、 `auth/state.rs` の `verify_session`。 [conv:-]

## 修正差分の独立再レビュー

残存指摘0件。専用の読取りは実run・物理的な同じ前面と種類を照合し、通常表示の観測IDの失効をまたいで保持する。通常の観測・連携・入力の証明へ採用せず、結果公開時まで現在の所有・実行・期限を確認した。最終利用時刻を更新しない認証照合に変更した。
