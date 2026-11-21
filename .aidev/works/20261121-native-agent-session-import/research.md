# 調査 · エージェント会話の受取りとPJ保存

## 調査の問い

1. 固定版の受取りが検証するデータ、所有者、作業先と公開物は何か。
2. 現行Rustの転送・接続・PJ照合・保存をどこまで共有できるか。
3. 書込みと完了応答の間で切断した場合に、利用者が何を確認できるか。

## TypeScriptの処理と試験入力

固定版は `176b20258b2082fa92b70abebc07e08e3023caef`。

- `packages/server/src/work/SessionTransfer.ts:96–138` は送信元のメタデータ、選択した接続と作業先、所有者、offset、64KiB、標準Base64の再エンコード照合を使う。完了時に合計サイズ、SHA-256、記録のエンジンIDとJSONLを確認する。 `packages/cli/src/commands/work.ts:70–82` はAの会話と選択したBの対象を照合して転送する。
- 同 `SessionTransfer.ts:130–159` の公開物は `.soda/agent-memory/<元ペインUUID>/handoff-<転送UUID>/`、逐語の `transcript.jsonl`、引継ぎ案内、エンジン別のメモ。案内に現在PJ、種類、会話ID、同じ作業先にあるwork memoryの場所を載せる。以降の標準履歴登録とcwdの変更は次工程で扱う。固定版では保存先をファイルごとに埋めて失敗時に掃除する。
- `packages/server/src/work/SessionTransfer.test.ts:19–24,47–130` はClaudeの「task」、メモ「keep tests focused」、Codexの「remote task」、所有者違い、破損、初期の切断、公開中の失効、同じPJパスの照合に対応する入力を持つ。Rustでチャンク境界と物理OpenSSH切断を増やして検証する。
- 固定版はメモの本文を開始メタデータに含める。現行Rustの書き出しは資源とバイト数をメタデータに置き、本文を64KiBの共通片で転送する。

## Rustで確認した実装

- `crates/protocol/src/agent_transfer.rs` にUUID、予約名、バイト上限、転送メタデータがある。 `runtime/work_transfer.rs` の `Broker::slots` が実FDを所有した転送4枠、`Owner` が通常の認証とSSHの物理アタッチを持つ。 `snapshot_io` は未公開I/Oを取消可能にし、早めのエラーの後も実I/Oまで枠を保持する。
- `runtime/ws.rs::client_message_bytes` と `runtime/machines/proxy/websocket.rs::check_browser_input` は通常と機能別の制限を持つ。64KiBのBase64は87,384バイトで、既存の汎用枠を超える。中継とBの両方でメソッドを限定した例外が必要。
- `agent-usage/src/source/export.rs::Transcript` は容量制限のあるJSONLを読み、記録バイトを保ってSHA-256を出す。Claudeの該当ID、Codexの最初のsession_metaと各同種行を照合する。書き出しは改行の無い末尾を捨てる。受取りは宣言された範囲を全部検証し、末尾が欠けていれば拒否する。
- `runtime/panes/source.rs::{observe_workspace,with_workspace_epochs}` は設定済みPJと更新世代を固定できる。 `runtime/work_binding/transaction.rs::Project` と `sodashitsu_workspace_files::{project_instance,open_project}` はstatとstable handleを照合する。 `runtime/work_binding/memory/directory.rs::Area` は公開先の親三層をnofollowで開き、所有者・モード・各ディレクトリーの同一性を確かめる。
- `persist/src/file.rs::initialize_child_inner` は完全な段階的な同梱ファイルを持たない空のディレクトリーを公開する。 `persist/src/atomic.rs::PreparedWrite` はファイル一つの非上書き公開、最後の前検査、確定済み・不明の効果を扱う。ここで使われるディレクトリーFD、 `RENAME_NOREPLACE`、 `Context` の公開状態を、複数の完成ファイルを含むディレクトリーに適用できる。
- `workspace-files/src/fs.rs::{read,read_inner,managed_root,managed_edit_path}` は `.soda` の読取りと `.soda-tmp-` の除外を区別し、エージェントのスコープ付き編集には別の制限を持つ。既存PJ APIで短い案内ファイルを再取得することで、公開応答を失った場合の確認ができる。32MiB転送本体を既存のテキスト閲覧の上限に収める必要はない。
- 隔離したディレクトリーで、既に中身のある公開先への `RENAME_NOREPLACE` はEEXISTを返し、先行ファイルと準備済みファイルの両方を保持した。未使用の名前ではrename後に完成した二ファイルを観測し、準備名は消えた。

## 設計への申し送り

準備中は状態ルートの匿名FDに書き込む。既存の転送枠とPJの所有権を再利用する。PJへの公開では `.soda-tmp-` の専用の準備先を使い、名前と実FDの同一性を照合してディレクトリーを作成専用で公開する。公開許可を接続・PJの世代で同期的にとり、すでに受け付けたrenameの処理結果と応答が届いたかを区別する。開始応答に含めた相対公開先から、同じPJの案内を確認する。
