# 調査 · ファイルを作業ペインへ持ち込む

## A1 · TypeScript版の仕様と実装

固定 `176b20258b2082fa92b70abebc07e08e3023caef` の `docs/file-links.md` に、端末へのドロップ、内容をコピーする場合の名前・上限・保持条件がある。`packages/web/src/term/FileTransfer.ts` はファイル名とサイズを渡し、固定サイズに分け、終了のパスを受け取る。 `packages/server/src/file/FileUploads.ts` は接続内の送信状態、順序・完全長、全体と無通信の期限、途中のファイル回収を所有する。前版のRPC名と保存状態を移す必要はない。現在の通常操作として、保存する実バイト、名前、256MiB、ファイル期限と同じペインの入力先を引き継ぐ。

## A2 · 現行の接続と実行の保護

`crates/server/src/runtime/http/clipboard_image.rs` は認証済みの物理管理WSとHTTPのセッション、正確なpane/runを照合し、受信中の失効を購読する。 `runtime/lifecycle.rs::ConnectionGrant::publish` は認証と物理接続を短い同期処理まで保持し、`runtime/panes/owner.rs::BindingRun::while_current` は同じ実行の終了と排他できる。 `runtime/panes/hub.rs::Operation::ClipboardRun` は通常接続と正確な稼働runの権限を返す。画像経路と同じ要件を、用途を示す名前を整えて共用できる。 `runtime/http.rs` は画像のボディーを通常の小型バッファ制限から外し、その専用口で受信上限を適用する。

## A3 · プライベート保存と回収

`crates/persist/src/atomic/directory.rs::PreparedDirectory` はプライベートな一時ディレクトリに排他的にファイルを書き、0600・同じ所有者・リンク数・名前・同じ親を検査し、一括で公開する。認可を短い実renameまで維持する既存例は `atomic.rs::PreparedWrite::commit_with_publication` と `runtime/clipboard_images/storage.rs` にある。 `ParentDir` は既存の親の照合、名前の上限付き列挙とdescriptorへの操作を提供する。管理対象の完全な名前と固定の内部記録を検査してから、その専用ディレクトリだけを回収する。

## A4 · メモリーと停止

`crates/persist/src/operation.rs` のOperationPoolは準備の取り消し、処理中、結果不明と完了を区別する。既存のクリップボードは小さい画像の全体バッファを持つ。ファイル側は既存の限定されたディスクワーカーと固定長のキューを使い、本文を受けている間も管理WSの切断とPTY終了を監視する。入力キューのドラッグ順序は次の作業で現行Vueの `Client::pump` と結線する。
