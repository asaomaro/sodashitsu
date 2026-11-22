# 独立レビュー · Linuxのネイティブ会話ウィンドウ

## タスク点検ログ

- [must][conv:-] `conversation.rs::Connection::frame` 通常管理WSの構造変更通知を会話応答として拒否していた。通知のヘッダーを別に処理し、会話固有の上限と切断の判定から外した。大きな通知を使った回帰試験は修正を外すと `left: Err(Protocol)`、`right: Ok(None)` で失敗する。再点検の残指摘0件。
