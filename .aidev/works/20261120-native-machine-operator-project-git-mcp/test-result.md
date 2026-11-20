# 検証 — 担当MCPの固定Git情報

配布用コミット fb8e5e251a41249cfc7e1dc6c82b127cced39bf0 を外部の独立worktreeでreleaseビルドした。Rust110件、Node.js SDK14件、実OpenSSH3シナリオ、実CodexとClaudeのツール検出2件が通過した。私用の設定から分離したHOMEとTMPDIRを使い、外部worktreeの追跡対象が試験で変わらず、smoke設定52件が復元されたことを確認した。 [生ログ](external-machine-operator-project-git-mcp-r1.log) [実行証跡](external-machine-operator-project-git-mcp-r1.json)

| 条件 | 結果 |
| --- | --- |
| AC1 | 四操作の入力形とCLIの型を確認した。通常Gitの状態、履歴、既定・指定ファイルの差分、ステージ済み差分、コミット差分が、両SDKの4実PTYから受け取ったCLIとMCPの結果に一致した。未知・履歴の範囲外・AのGit IDは commit_not_found となった。 |
| AC2 | Aのルートと実cwdに置いた別のGitと、Bの隣接ディレクトリのステージ済み・未ステージ・未追跡を除外した。Bの通常応答とB由来の拒否を止めてからログアウトし、公開前のゼロバイトでは stale_pane を返した。1バイトを送った場合は残りの行を送らず、実stdioが元IDの不完全応答エラーを返した。 |
| AC3 | エンコードした有効なGit差分がGitの上限95%以上でも、正規化したパッチを同じIDのMCP応答一件に包めた。既存のfileとexec、通知を受けても停止を発行しないこと、開始応答喪失後の副作用一回と回収を実SSHで確認した。 |
| AC4 | 両SDKの4実PTYと実OpenSSHで検証した。Bの一つのコミットに含まれる固定外の変更を除外した。通常ペインと、物理切断の前後で同じPIDと開始時刻を持つ旧ペインで、元IDに対応したデータなしの拒否を確認した。 |

Bの応答を保持資格なしで書き出す形と、以前のMCP出力上限に戻す形をそれぞれ負の対照として試験し、該当試験が失敗することと、ソースを復元した後の成功を記録した。 [負の対照](review.md#タスク点検ログ)

## 起動確認

    smoke: pass (exit 0, 2 本)
