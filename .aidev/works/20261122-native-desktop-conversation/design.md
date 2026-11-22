# 設計 · Linuxのネイティブ会話ウィンドウ

## 起動と表示

`soda-desktop-assistant conversation --url http://IP:PORT --workspace UUID --pane UUID --run UUID` を用意する。数値ループバックと既存の認証を通知窓と共通に検証する。GTKは接続状態、スクロールできる会話本文、更新と閉じるを表示する。本文はプレーンテキストとして表示する。利用できる出所は現行の管理購読が返すClaude CodeとCodex。（AC1、AC3）

## 会話の取得

接続の開始時に `agent_conversation_source_watch` を発行し、応答に対応する購読IDと現在の会話を読む。現在の会話がある場合は `agent_conversation` でページを読み、メッセージの一意なIDと時系列を維持する。ページの一件には現行の1 MiB上限を使い、表示は最新100件かつ合計1 MiBまでに保つ。初回と手動更新は後続カーソルを最大8ページずつ読む。残りがあるときは続きの位置を保持し、次の手動更新で読み進める。空、部分、失敗を表示上区別する。（AC1、AC2）

## 現在性と終了

購読の変化イベントを受けたら本文とカーソルを捨て、同じ接続に新しい購読UUIDを発行して同じrunの出所を再照会する。実行が終わったなら状態を提示する。無効になった要求番号の遅着は採用しない。接続の断線と認証の失効でも本文を消し、再接続で同じrunを検証する。GTKの閉鎖時はワーカーの終了を待つ。PTYに対する変更操作は発行しない。（AC2、AC3）

## 依拠する既存の事実

- [調査](research.md)の `Query::Source` と `Page::encode`、現行の認証付き管理WS、固定TypeScript版の `AssistantChat::append`。
- RTとGTKの閉鎖の構造は、通知の `crates/desktop-assistant/src/main.rs::Worker`。

## 検証

- AC1。実Sodashitsuと隔離したClaude CodeまたはCodexの記録で、実GTKの本文の順序とロールを観測する。任意のHTMLに見える記録も本文として表示する。
- AC2。複数ページ、続きの追加と更新、旧会話の応答保留中に出所を更新する。合成記録は一つの同じ実runに結び付け、画面に出る内容を照合する。
- AC3。切断、認証失効、実行交代、ウィンドウ閉鎖で表示とWSを観測する。別接続と同じ実PTYの存続を確認する。
