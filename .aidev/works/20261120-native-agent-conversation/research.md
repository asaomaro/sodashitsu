# 調査 · 現在のペインの会話記録

参照したTypeScript版は `/workspaces/sodashitsu-main-live-assistant-agents` の `176b20258b2082fa92b70abebc07e08e3023caef`。以下のTypeScriptパスはその版を指す。Rustのパスはこの作業ツリーを指す。

## 調査の問い

- Claude CodeとCodexで本文と続きの位置をどのように選び、同名の記録をどう見分けるか。
- 現行Rustのファイル検証、実ペインと会話の認可、SSH経路で再利用できる入口はどこか。
- 長い行や同時追記、遅延した返信が読み込み量・認可に及ぼす影響は何か。

## 判明した事実

- `packages/server/src/conversation/ConversationService.ts:27` の `recordMessage` は、Claudeの `row.message` とCodexの `response_item.payload` の `user`・`assistant` を対象にする。文字列か `text` / `input_text` / `output_text` のブロックを順に改行で結合し、空白だけの本文、`isMeta`、先頭の環境説明やローカルコマンド注記を省く。上限はJavaScriptの文字列で8192コード単位。`timestamp` が文字列なら応答に付ける。
- 同ファイル `source`（100行）と `page`（140行）は、現在のエージェントの種類と記録を対応づけ、読み取りの後も種類・会話IDを照合する。`read`（148行）は1MiB窓、抽出後100件、完全な改行境界のバイト位置。壊れたJSON行、長い本文、最後の未完行は一部表示となる。窓先頭から行全体を取れない時は最大16MiBまで改行を探して次に進み、改行が無ければそこで止まる。ファイル位置由来のIDは `kind:sessionId:offset`。`revision`（110行）は、ファイルのdev/inodeと、指定位置を越えない先頭・最後の最大4096バイトをSHA-256で照合する。
- `packages/server/src/conversation/ConversationService.test.ts:32`〜`:101` は過大行、105件の境界、混在するtool結果とシステム行、未完行の固定入力を持つ。`packages/protocol/src/conversation.ts:27` のパラメーターのoffsetは整数で最大1GiB。`packages/server/src/surface/methods/conversation.ts` は `page` を `agent.conversation` につなぐ。履歴一覧と再開は別のメソッドですでに分かれている。
- `packages/server/src/usage/claudeSource.ts:43` の `searchRoots` は同じ会話IDを持つ候補の更新時刻を比較する。`packages/server/src/agent/codexSession.ts` はサーバー側で設定された `sessions` の日付ディレクトリーを探索する。TSの会話サービスは利用者が任意の記録パスを渡す入口を持たない。
- Rustは `crates/agent-usage/src/source.rs` の `Sources`、`Search`、`record_metadata`、`open_record`、`still_named` を使っている。`source/claude.rs` の `latest` が更新時刻を比較し、`source/codex.rs` の `read_candidate` がファイル名と最初の `session_meta.payload.id` を両方照合する。所有者・単一リンク・通常ファイル・ディレクトリーの現在性・探索上限を確認する。利用状況ではClaudeの子の記録も読む。会話本文が使う元記録の探索は共通化できる。
- `crates/persist/src/file.rs:343` の `BoundedFile::read_window_stable` は開いた通常ファイルの同じFDから指定範囲を読み、読取り前後にメタデータを再検査する。追記が読み取りの途中で起きた場合もファイルの変更として扱う。`file/directory.rs` の `ParentDir::open_exact` と `file.rs` の `verify_current` はパスの改名やリンク置換を照合する。
- `crates/server/src/runtime/panes/mod.rs:506` の `binding_scope` と `panes/work_binding.rs` の `BindingScope::check_report` は接続を認証し、対象runと会話報告の世代を検査する。`crates/server/src/runtime/agent_usage.rs` の `Broker::read` / `run` は読取り枠、実I/Oの寿命、ログアウト・会話切替・停止と再確認の経路を持つ。`http/agents.rs:156` の利用状況は通常ログイン向けのHTTP入口で、SSHのactorを対象から外している。
- Rustの質問は `crates/server/src/runtime/ws.rs` の `Method` と `ws/questions.rs` の `handle` を通る。質問本文送信では枠に入るように先にエンコードし、transportが受け付ける時点に同じ認可を再確認する。SSH用の `machines/proxy/websocket.rs` は現在のスコープを確認してから実トランスポートで中継する。`ws.rs:28` の通常のサーバーフレーム上限は1MiB。100件の長い文を抽出するとJSONのエスケープでこの値を越え得る。
- `machines/proxy.rs` はSSH経由の有限なHTTP処理を所有する。新しい会話読取りの現在スコープをどの方式で届けるかは、ローカルの会話認可とBへ付与する権限の両方に照らして設計する。

## 実装アンカーと注意

- 読取りの基点は `Sources` と `BoundedFile`。現在のユーザーが所有するエージェントのJSONLを扱う。利用状況が使うprefix・tailと、今回の本文窓は予算を個別に確認する。
- JSONLのカーソルにはUTF-8でのバイト位置を使う。本文の切詰めは文字の境界を守る。ファイルの置換と普通の追記を区別できる続きの識別方法を決める。転送用のJSONLの保存は親T8.07の後続作業で扱う。
- `ws.rs` の受信ループが読取りI/Oを待つ間に、同じ接続の閉鎖を処理できるかを設計で確認する。受け付けた読取りと結果の公開を分け、認可を保持したままファイルI/Oを行わない。実バイト、返信の受付時点、取消後の実処理の回収をそれぞれ試す。
