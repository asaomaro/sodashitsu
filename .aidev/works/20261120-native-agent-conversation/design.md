# 設計 · 現在のペインの会話記録

固定TypeScript版の本文抽出・改行位置と、Rust版の既存のファイル探索・ペイン認可を組み合わせる。参照元と実装の起点は [調査](research.md) に記録した。

## 本文とページ（AC1、AC2）

- Rustの利用状況が使うClaude/Codexの探索を共有する。Claudeの候補は現行の更新時刻順、Codexは日付ディレクトリー・名前・先頭の `session_meta.payload.id` を照合する。会話の読取りは元の記録を使う。1操作の探索数、通常ファイル・所有者・単一リンク、開いたディレクトリーとFD、読取り前後のファイルの現在性は `crates/agent-usage/src/source.rs` の `Sources` と `crates/persist/src/file.rs` の `BoundedFile::read_window_stable` を使う。 [探索と同一性の根拠](research.md#判明した事実)
- 固定版 `ConversationService.ts:27` の `recordMessage` と同じ順に、Claudeの `message` とCodexの `response_item.payload` をユーザー・アシスタントのテキストへ変換する。空白、メタ、システム由来の定型行、テキスト以外のブロックは除く。可視のテキストブロックは改行で結合し、UTF-16で8192単位以内をUnicodeスカラーの境界で切る。切詰めは `partial` に反映する。IDは `kind:session_id:record_offset`。時刻ラベルは、Rustの公開上限として文字列64バイトまで返す。 [抽出とテスト入力の根拠](research.md#判明した事実)
- 固定版の `read` と同じく、先頭か有効な続きから1MiB読取り、抽出後の100件を上限とする。壊れた中間行は省略を通知して次へ進む。窓の先頭の行が1MiBを越えた場合は最大16MiBまで窓を繰り返し、完全な改行の後から続ける。Rust版は1MiBの通常WS応答に収まるようメッセージのJSONバイト数を数え、入り切らない次の表示メッセージ行の手前で区切る。 [固定版の窓とRustの上限](research.md#判明した事実)
- `cursor` は `{offset, revision}`。`offset` は記録の既存Rust上限に揃えた0〜2GiBの整数、`revision` はSHA-256の小文字16進64桁。読み取る範囲は開いた記録の長さまでなので、返す位置も2GiB以内に収まる。入力を省略した時は先頭の0から読む。固定版の `revision`（`ConversationService.ts:110`）と同じ範囲の先頭・末尾各4KiBとファイルの同一性を照合し、Rust版の続きの確認に使う。追記は照合済みの位置に影響しない。読取り中の変更は同じ操作期限で一回取り直す。 [ハッシュと安定読取りの根拠](research.md#判明した事実)
- `end` は消費した最後の完全行の直後のカーソル。最終行まで消費したら `next` は `null` とし、後の追記は `end` から読む。件数・WS容量・窓の都合で続きがあれば `next` に同じカーソルを入れる。未完行を見つけたらその手前を `end` にして `next` は `null`、`partial` は `true`。16MiB以内に次の改行が無く進めない場合は、入力位置を `end` にし、`next` は `null`、`partial` は `true`。改行が見つかって飛ばした時は `partial` を `true` とし、見つかった直後まで進める。有効な記録で抽出対象の行が無いときは空の `messages` を返す。

## APIと権限（AC3）

- 現行の `soda.v1` WebSocketへ `agent_conversation` を追加する。通常の `/api/v1/ws` と既存のTerminalClientスコープのWSから利用する。入力は `workspace_id`、`pane_id`、`run_id`、`kind`、`session_id`、省略可能な `cursor`。現行報告と、種類と会話IDの組を照合してから記録を開く。出力は照合した種類と会話ID、メッセージの `id` / `role` / `text` / 任意 `at`、読取り済みの位置 `end`、直ちに続きがある場合の `next`、`partial`。
- `invalid_request` は未知キー、不正なUUID・会話ID・ハッシュの形式、行途中の位置。`agent_changed` は元のrunや会話が変わった場合、記録の縮小、カーソルの照合不一致、同じ期限内の再取得が失敗した場合。`agent_not_found` は会話の報告または読める記録が無い場合。`capacity` は画面または全体の処理枠の超過。`agent_cancelled` は接続が有効なまま処理期限に達した場合。内部エラーは `unavailable`。接続、ログイン、接続先スコープ、サーバーが終了した場合は接続を閉じる。権限のない要求は `authentication_required` とする。 [既存のエラーと送信経路](research.md#判明した事実)
- カーソルの照合を改行境界の検証より先に行う。記録の置換で改行位置も変わった場合は `agent_changed` を返す。
- サーバーは接続から `CallerGrant` と `ConnectionGrant` を作り、現行の `agents::Context` と `Panes::binding_scope` で実ペイン、ワークスペース、run、報告された種類と会話IDを確認する。Aの現在の接続先スコープは要求をBへ中継する。記録場所とファイルはBが選ぶ。通常ログインで選択していない接続先の会話情報は渡さない。
- 既存の利用状況で使う `crates/server/src/runtime/agent_usage.rs` の `Broker::run` に沿って、`OperationPool`、同時2件、4秒、停止と回収の流れを利用する。接続ごとに処理中の要求を一件に制限し、所有したI/Oの結果を受信ループの別イベントで受ける。ファイルI/Oを待つ間もWS閉鎖と失効を処理する。期限や元の報告の終端は実I/Oへ通知し、呼出元がなくなってもFDが返るまで枠を保持する。 [処理の所有と報告世代](research.md#判明した事実)
- I/O終了後と transportの同期受付時点に、接続・作業先・run・報告世代・期限を照合する。`BindingScope` と現在のrun/報告ゲート、接続の `publish` を使う。必要なエンコードと待機はゲート取得前に済ませ、ゲートは同期 `start_send` の間だけ保持する。SSHの物理スコープは既存のA/Bの中継で確認する。

## 受け入れの対応

- AC1 · TypeScriptの105件と異なる本文形をRustの契約例にして、ページの順序とID、抜ける種類、行途中の位置を確認する。
- AC2 · 同一のファイル検査を利用状況と会話の両方から通し、Codex候補のヘッダー、改名、過大・壊れた・追記中の行、Unicodeとエスケープの予算を確認する。疎ファイルまたは同じ読み取り境界のfixtureで最大位置ちょうどの `end` は次の要求に使え、1バイト超過は拒否することを確認する。
- AC3 · 実ペインの報告と実WS、隔離OpenSSHで応答元を観測する。枠と実FDの所有を止め、要件に列挙した各失効後に本文を送らず、解放時点またはサーバー停止の完了を確認する。
