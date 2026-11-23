# 検証 · sodactlで担当と実行の利用状況を読む

固定 `038b1632` の配布用 `soda` と `sodactl` を別作業ツリーでビルドした。実PTYと試験専用のサーバー、認証、HOME、ログを使用した。`soda` のSHA-256は `c3f3ad517cfbf25f435fb5ccbc2a8f919c188d1bbe5b0665d02e5aab83aed8b9`、`sodactl` は `14816c8e92e5489f63256a812383176d630289d1b9024f4bcf67c2a542a5e18f`。

- AC1。実PTYの固定Codexテスト実行から `get` を取得し、実HTTPの担当と一致した。`usage` のClaudeとCodexのJSONが既存HTTPと一致し、記録のトークン、合計、子の内訳とコンテキストを確認した。`subagents` は実PTYの報告から1件のIDと日本語の種類を返した。
- AC2。無効なUUIDで2、同じペインの実行交代で1と `AgentRunChanged`、実ログアウトの後で3と `AuthenticationError`。いずれも標準出力は空。別runの応答、重複フィールド、別の結果形式、短縮UUID、安全な接続先でない指定をユニットテストで確認した。
- AC3。実サーバーの停止と再起動、現在のrunの交代、ログを更新しないことを既存の実報告と照合した。配布CLIの67テスト、実PTYの観測・利用量・サブエージェントの回帰、Rust書式の2コマンドが成功した。 [検証ログ](evidence/fixed-aidev-smoke.log.gz) [利用手順](../../../docs/sodactl.md#現在の担当とペインの利用状況を読む)
