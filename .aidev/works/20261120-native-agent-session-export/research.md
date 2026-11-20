# 調査 · 現在のエージェント会話の書き出し

## 調査の問い

1. 固定版が、選んだ会話の記録、完結行、プロジェクトメモをどう選ぶか。
2. 認証・中継・実I/Oとデータ上限のうち、現行Rustからどこを共有できるか。
3. 転送のデータを1MiBのWS枠と軽量なサーバーで運べる形にするには何を制限すればよいか。

## 判明した事実

TypeScriptの参照版は `176b20258b2082fa92b70abebc07e08e3023caef`。プロダクトの実装とテストを両方確認した。

- `packages/server/src/work/SessionTransfer.ts:45–95` の `exportStart` はペインの会話報告を見て、`ConversationService.locate` と `safeFile.openVerified` を使う。サイズは実ファイル32MiB、終端に改行が無ければ最後の未完行を捨てる。開始直前の報告を再取得し、種類とIDが変わった場合は結果を作らない。
- 同 `SessionTransfer.ts:34–44,89–95,198–216` は開始の非同期処理を含む同時4件、5分期限、所有WS、最大64KiBのチャンク、終了位置で空の完了片、接続終了時の削除を管理する。同一の転送IDとoffsetから読み直せる。
- 同 `SessionTransfer.ts:62–83,217–234` はClaudeの記録の隣の `memory` から通常のMarkdownを列挙し、個々の上限64KiB、32個・計512KiB、予約された引継ぎファイル名とリンクを除外する。Codexのグローバルメモを除く理由を警告で返す。会話は厳格なUTF-8のJSONオブジェクト列、ClaudeのID群、Codexの先頭session_metaを確認する。
- `packages/server/src/work/SessionTransfer.test.ts:19–24,47–97` に、Claudeの「task」とメモ「keep tests focused」、Codexの「remote task」、接続を失って開始が成立しないfixtureがある。 `packages/protocol/src/work.ts:21–36` が転送のID、メタデータ、offset、base64を制約する。 `packages/cli/src/commands/work.ts:70–82` のCLIがAのWSで取得し、BのWSにメタデータと各チャンクを送る。Vueが直接このメソッドを呼ぶ箇所は参照版の呼出元検索では見つからなかった。

## 実現性 / 影響範囲

- `crates/agent-usage/src/source/conversation.rs::read_page` はClaudeの最新候補とCodexの日時階層から `Record` を選ぶ。同じ候補選択を渡せば、表示が指すファイルと書き出すファイルを一致させられる。 `Record::still_named` と `BoundedFile::read_window_stable` が、所有者・物理ファイル・各窓の一貫性を確認する。一貫した版を取れないときは再要求できるエラーを返す。
- 32MiB全量のVecやJSON配列を保持せず、検証済みのFDから小さな窓で匿名の一時FDへ移せる。隔離した `/tmp` と作業領域で `O_TMPFILE` の書込み、位置指定読取り、名前とリンクの不在を確かめた。lock内 `tempfile 3.27.0` のLinux実装はこれを先に試し、代替の作成直後のunlink失敗を無視する。使う場合は保持済みの私有ディレクトリーを渡し、書込み前にFDのリンク数0を検査する。これで対応外のファイルシステムでも名前の残るデータを書き込まずに済む。
- 現行会話の `BindingScope::publish_report` は、対象ワークスペース・run・報告世代・通常WS・Bの実アタッチを同期処理に結ぶ。 `ConnectionGrant::id` は接続ごとに異なる。 `OperationPool` の待機と回収を共有しながら、長時間保持する転送の4枠を会話読取りの2枠と区別できる。同じ世代から取得を確定したスナップショットは接続・転送IDに所有させることで、同じoffsetを再取得できる。
- `runtime/ws.rs` の出力枠は1MiB、Aの `machines/proxy/websocket.rs` は通常入力16KiBに質問回答だけの例外を持つ。64KiBの返却片はbase64で最大87,384バイト。取得要求側は短いID・位置だけなので既存入力枠に収まる。メモ本文を開始応答のJSON文字列へまとめると制御文字によるエスケープが増える。短いメタデータにメモ名・バイト数を置き、本文を共通のチャンク形式で得ると、同じ枠で通常WSとBを通過できる。

## 実装アンカー

- 記録の選び方と実FD `crates/agent-usage/src/source/{conversation.rs,claude.rs,codex.rs}`、ファイル証明は `source.rs::Record` と `sodashitsu-persist::BoundedFile`。
- スナップショットの開始権限は `runtime/panes/work_binding.rs::BindingScope`、読取りと期限の所有は `runtime/agent_usage.rs::Broker` と `sodashitsu-persist::operation::OperationPool`。
- WSの結果待ちと同期的な応答受付は `runtime/ws/{conversation.rs,history.rs}`、中継範囲と物理接続は `runtime/machines/{scope.rs,proxy/websocket.rs}`、`runtime/bridge/realm.rs`。
- 将来の入力側では `PreparedWrite` のCreateOnlyと最後の同期確認、`runtime/work_binding` のPJ物理照合とメモ場所を共有できる。受信・公開・CLIの検証はこの作業には含めない。

## 設計への申し送り

開始は既存の現会話読取りと同じ権限を持たせる。WSの開始結果からは匿名のスナップショットIDと短いメタデータを返し、内容を固定長の片として読む。元ファイルの差し替え後も確定済みの内容を保つため、5分の期限と物理回収を独立して管理する。TSの元ファイル・予約名・上限と検査対象を保ちながら、転送の載せ方はRust版の現行プロトコルに合わせられる。
