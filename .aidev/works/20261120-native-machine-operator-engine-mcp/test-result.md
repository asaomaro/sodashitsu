# 検証 — 担当エンジンのMCP自動登録

外部の独立worktreeで配布用コミット 9f9344b907aa7cde6016f69e662e0bc1e05e797a をreleaseビルドした。Rust193件、Node.js SDK14件、実OpenSSH4シナリオ、実Codex・Claudeの検出2件、Chromium1件が通過した。試験は個人設定から分離し、一時HOMEとTMPDIRで行った。追跡対象が未変更で、smoke設定52件が復元されたことを証跡と照合した。 [生ログ](external-machine-operator-engine-mcp-r1.log) [実行証跡](external-machine-operator-engine-mcp-r1.json)

| 条件 | 結果 |
| --- | --- |
| AC1 | 実Codexの一覧とClaudeがループバックへ送ったAPI入力で、生成済みのMCPサーバー名に対応する remote_work を確認した。依頼の本文は空行に続く一つの末尾引数で、同じバイトを保った。 |
| AC2 | 同じ配置場所の実CLIを起動し、空白・引用符・バックスラッシュ・日本語を含む実パスを両形式で解析できた。四つの環境変数は値を引数に含めず、同じペインの環境から子へ渡した。 |
| AC3 | 配置場所のCLIが欠落・リンク・実行権限なしの各条件で、Bに engine_unavailable を報告した。PATHと作業ディレクトリの同名CLIを経由せず、新規通常ペインを起動できた。別の登録名の既存設定を保ち、Claudeの既存ペイン報告フックでの追加入力も再確認した。 |
| AC4 | Codex/ClaudeとRust/Node.js SDKの4組の実PTYで、Aの二つの同名ファイルを除外し、Bの本文と一回の副作用を確認した。両エンジンで通常ペインを拒否し、実SSH切断の後は以前と同じPID・開始時刻の4PTYで認可を拒否した。 |

Codexは隔離したApp Server、ClaudeはループバックのAPI入力の観測を使った。ツールの発見を実エンジンで確認し、Bへの操作はAの実ペインに組み込んだ検証器で実行した。Chromiumでは承認から実際に起動したローカルペインを開く画面の操作を確認した。

## 起動確認

    smoke: pass (exit 0, 3 本)

最初の集計器で正規表現と証跡の改行のエスケープを重ねたため、smokeが通過した後の集計に失敗した。生ログのSHA-256を照合し、各テスト結果行を直接読み直して有効なJSONに収めた。

## 最終レビュー後の再検証

配布用コミット 2900789c2b379922f9e6c4b02abc214c05ec788e で、Rust14件、実Codex・Claudeの検出2件、4組の実PTYとOpenSSHを使うシナリオ1件が通過した。既存の別サーバーが同じ remote_work を公開する状態で、今回の登録名でもツールが検出され、各ペインの設定と初期指示が同じ登録名を持つことを確認した。Node.js SDKの単体試験、旧来の実OpenSSH経路とChromiumの判定はR1の記録を参照した。 [生ログ](external-machine-operator-engine-mcp-r2.log) [実行証跡](external-machine-operator-engine-mcp-r2.json) [負の対照](review.md#最終独立レビュー-r1)

    smoke: pass (exit 0)
