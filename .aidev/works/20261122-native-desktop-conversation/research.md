# 調査 · Linuxのネイティブ会話ウィンドウ

- 固定TypeScript版 `176b20258` の `packages/desktop-assistant/src/assistantChat.ts::AssistantChat` を確認した。メインプロセスで会話の出所を決め、画面に渡す前にメッセージIDで重複を除き、最近の100件を残す。出所が変わるとカーソルと本文を捨てる。取得の同期に使う旧固有のIPCを現行Rustの画面へ追加する必要はない。
- Rustの `crates/server/src/runtime/ws/conversation.rs::Query::Source` は、認証・ワークスペース・ペイン・runを確認した管理WebSocketで、購読UUIDとClaude CodeまたはCodexの会話の出所を返す。対象が未報告なら `source` はnull。 `source_changed` は出所が変わった購読を終了し、同じ購読IDを通知する。
- `Query::Conversation` と `crates/protocol/src/agent_conversation.rs::Page::encode` は、選択したrunと特定のエンジン・セッションの本文、`end` と `next`、部分表示を返す。ページの取得・送信を実行や認証の失効で遮断する。読み取る記録のディレクトリを画面から指定する必要はない。
- 既存の `crates/desktop-assistant/src/main.rs` と `notices.rs` が、環境変数の認証をループバック管理WSに渡す方法と、GTKが閉じられた際にTokioの専用ワーカーを終了する方法を持つ。テストは `scripts/smoke_agent_conversation.py` の実記録と `scripts/desktop_accessibility.py` のGTK観測を再利用できる。

## 実装アンカー

- 現行の受け口。 `crates/server/src/runtime/ws/conversation.rs`、`crates/protocol/src/agent_conversation.rs`、`agent_summary.rs::SourceWatch`。
- 画面とライフサイクル。 `crates/desktop-assistant/src/main.rs`。会話を取得して出所を保持するモジュールは同じcrateに置く。
- 既存の実データ試験。 `scripts/smoke_agent_conversation.py`。隔離サーバーと実GTK・PTYの試験は `scripts/smoke_desktop_notices.py` を参照。

## 実装時の注意

runと会話の出所は独立して変わる。元の購読ID、要求番号、会話の識別子を照合し、切替後の古い応答を採用しない。Rust側の表示上限を設け、100件を超える古いメッセージを表示に保持しない。
