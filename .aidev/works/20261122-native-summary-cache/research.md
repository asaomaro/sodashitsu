# 調査 · 要約用の会話読み取りと保存

## 調査の問い

- Q1。固定TypeScript版では、どの記録をどの位置から要約し、いつ再利用するか。
- Q2。Rust版の現在会話の認定、記録の開き方と位置の照合をどこまで共有できるか。
- Q3。Rust版で、保存失敗と認証・run・会話失効をどこで観測できるか。

## 判明した事実

- F1。固定TypeScript版は `/workspaces/sodashitsu-main-live-assistant-agents` の `176b20258b2082fa92b70abebc07e08e3023caef`。`SummaryService.ts:51–98` は会話の種別とIDごとのキャッシュを読み、保存位置・記録のサイズ・同一性を比較する。`:227–289` で全体2件・同一会話1件を認め、モデル・設定・同一性が変われば先頭から読む。`:290–338` では50ページ・50MiB・本文100,000 UTF-16コード単位を目安にし、追記分が除外行だけなら保存済み本文のまま位置を進める。`:351–395` は元会話と既読位置を再照合してから結果を保存する。
- F2。固定版 `ConversationService.ts:110–127` の記録同一性はdevice/inodeと、先頭・指定位置直前の各4KiBを照合する。中間の全バイトを反復して再読しない。Rustの `crates/agent-usage/src/source/conversation.rs:160–181` も同じ種類の材料をSHA-256に入れ、位置も含める。双方のSHA-256への入力形式は別のため、Rustの新規データはRustの現行Cursorを使う。
- F3。Rustの `crates/server/src/runtime/ws/conversation.rs:37–122` は、操作WSから `CallerGrant` と `ConnectionGrant` を取得し、`Hub::conversation_scope` と `agent_usage::Broker::conversation` へ渡す。`crates/server/src/runtime/agent_usage.rs:123–170` は現行の報告種別と会話IDを照合し、読取り枠を予約して実作業へ渡す。`runtime/panes/work_binding.rs` の `BindingScope::check_report` と `publish_report` は現在の報告・run・接続を照合できる。
- F4。`crates/agent-usage/src/source/conversation.rs:59–117` の `with_conversation_record` は安全に開いたファイルを使い、元ディレクトリの認定とログ候補の上限を維持する。`:119–157` の `read_record` はCursor位置、位置直前の改行、Cursorの照合、型付けした会話のページ、開いた記録が現在も同じ名前を持つことを確認する。`crates/persist/src/file.rs:419` は、開いた記録のmetadataを各窓の前後で検証する。
- F5。`crates/agent-usage/src/conversation/tests.rs:30–105` には固定TypeScriptの105行、Claude Codeのツール結果除外、Codexのメタ・生成メッセージ・ツール出力除外の試験がある。`crates/protocol/src/agent_conversation.rs` の `Cursor` と `Page` は読み終えた位置と既読窓の同一性、more・partialを持つ。プロトコルの単一ファイル上限は2GiBで、複数ページ集約には個別の走査上限が必要になる。
- F6。`crates/server/src/runtime/storage.rs:496–554` の通知保存は、`StateFiles` の操作プール、安全な親のリース、`PreparedWrite`・原子的置換を使い、置換前失敗と置換後に結果が不確かな失敗を区別する。`crates/persist/src/atomic.rs` の `PreparedWrite::commit` は対象リソースの所有権を照合する。

## 影響範囲

現行記録の参照は `agent-usage` と `persist`、受理と終了待ちは `server/runtime`、保存・読取りは現行の `StateFiles` に関係する。本作業の受理・検証はClaude CodeとCodexのLinuxの既存ファイル経路を使う。

## 実現性とリスク

- 同一性付きのReader、キャンセルを持つ操作プールと置換APIが揃っている。複数ページを一つの同じファイルの版で読めるかと、追加された末尾を有界な回数で見直す必要があるかを設計で決める。
- サンプル窓の同一性は同一inodeの任意の中間改変まで保証しない。前後にある置換・切り詰め・窓内の編集と、実際に開いたFDの途中変更は別ケースとして試験できる。根拠はF2、F4。
- ハッシュ済みの投影と外部の要約実行が分かれた後の保存は、現行の報告・認証と保存の線引きを要する。試験済みの準備→置換→結果の区別を使える。根拠はF3、F6。

## 実装アンカー

- A1。実記録の安全な開き方、本文抽出、同一性照合は `crates/agent-usage/src/source/conversation.rs` の `with_conversation_record`、`read_record`、`revision` と `crates/agent-usage/src/conversation.rs` の `page`。要約用に再度JSONLの抽出規則を実装する必要はない。
- A2。現行の会話と作業先の認定は `crates/server/src/runtime/panes/mod.rs` の `conversation_scope` と `runtime/panes/work_binding.rs` の `BindingScope`。既存の `agent_usage::Broker::read_record` は処理の予約と終了待ちを持つ。
- A3。永続化と再起動は `crates/server/src/runtime/storage.rs` の `StateFiles` と `crates/persist/src/atomic.rs` の `PreparedWrite`。置換前を保留する試験の形は `runtime/panes/tests/notification_ws.rs` にある。

## 実装時の注意

`Page::end` の位置は採用しなかったJSONLの行も含む。読取りを止めた未完の末尾と、全文字が読み終わった除外行を区別する。根拠はF1、F4、F5。

## 設計への申し送り

既存のページReaderとCursorを共有し、要約でだけ必要となる最大走査量と保存境界を決める。会話への追記は古い位置の同一性を取り出して扱う。実ソースと永続コミットを分けて検証し、変更後の旧結果を成功として返さない。
