# 調査 · Web端末のドロップを現行入力へ組み込む

## A1 · 固定 TypeScript 実装

参照元は `176b20258b2082fa92b70abebc07e08e3023caef`。実装 `packages/web/src/term/useTerminalSurface.ts` はdropで入力先ペインを選び、同期で `readDropPayload` を呼ぶ。`FileTransfer.ts` はDataTransfer内のファイル項目を優先し、`webkitGetAsEntry` で分かるディレクトリを分類する。ページ全体では `packages/web/src/main.ts` が未処理のファイルドロップによる標準ナビゲーションを防ぐ。

同じ `FileTransfer.ts` は入力の保持をdrop時に登録し、成功パスを末尾空白付きで入力列に置く。20秒後には保留キーが解放される。入力先世代が変わった保留は破棄する。`packages/protocol/src/file.ts::quotePathForShell` のPOSIX分岐は安全な文字集合を除き単一引用符で囲み、単一引用符を `'\\''` として保護する。同 `image.ts::isPastablePath` は制御文字・方向制御・対をなさないサロゲートを拒否する。`ImagePaster.ts` は貼る時点の端末のbracketed pasteを使う。

## A2 · RustサーバーとVueの既存部品

`crates/server/src/runtime/http/dropped_file.rs` の認証済み専用口は `soda-connection-id`、`soda-run-id`、UTF-8 Base64URLの `soda-file-name`、十進 `soda-file-length` を受ける。256MiBのブラウザーFileをHTTPのBodyInitとして渡せるため、JSで全体をArrayBuffer化したりBase64化したりする必要はない。応答は201の `{"path":"..."}` 一件。状態ディレクトリ配下の `dropped-files/soda-drop-<UUID>/<名前>` に保存する。

`web/src/client.ts::pump` は入力の順序、物理接続世代、選択中ペインとrunを管理する。画像と同じ順序へファイルジョブを登録できる。ジョブのスコープはクリップボードと現在の `inputEntry` にある。失敗で同じ入力先に後続キーを流す経路と、所有の変更で全体を無効化する経路を既に持つ。`WorkspaceSession.vue::choose` は選択要求世代・物理世代、端末準備、実行の確認結果を持つ。`AgentTerminalWindow.vue` はローカルの固定実行で、URLフラグメントと生命期間を確認する。
