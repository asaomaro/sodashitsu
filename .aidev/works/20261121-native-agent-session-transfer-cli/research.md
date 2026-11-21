# 調査メモ · 会話転送を一つの CLI 操作に結ぶ

固定TSは `176b20258b2082fa92b70abebc07e08e3023caef`。`packages/cli/src/commands/work.ts:29–66` が送信元ペインと作業先の固定、エンジン・選択した接続・PJを決める。`:70–82` は書き出しを開始し、固定した種類・会話と照合し、受領を開始し、片を順に送り、対象だけで完了する。`packages/server/src/work/WorkContext.ts:26–54` は現在会話・PJのパスと実体を照合する。`SessionTransfer.ts:120–165` は原文、メモ、案内、登録済みのパス、案内付きのargvと警告を返す。

現行Rustで使える入口は `runtime/http/agents.rs` の通常ログインでの報告、`runtime/work_transfer.rs` と `runtime/ws/transfer.rs` の実接続所有・現行runの確認、 `agent_transfer` の型とバイト数、`runtime/machines` の現行のA/B選択、`crates/sodactl/src/machines.rs::remote_read` の接続確認と短い能力一覧。送信先が選択中であることは「machines/open」で得た接続とscopeを使う既存WSで担保する。`crates/sodactl/src/client.rs::http` は信頼済みCAとHTTP1を設定し、転送先を自動追跡しない。既にロックされた `tokio-tungstenite` と `reqwest::Response::upgrade` で同じTLS経路を使える。`Sec-WebSocket-Protocol` と `Origin`、接続ID、受理ヘッダーは既存WSに合わせて検査する。

現行 `work/binding` の保存契約はローカルの対象のみ。遠隔をまたぐ固定は `20261118-native-work-binding` の明示的な後続範囲。CLIの現接続に対する対象選択と、永続化した遠隔固定とを要件段階で明確にする。元の種類・会話が変わったときに新しい会話を黙って転送しない。作業先は既に設定されたPJを確認し、物理作業は受領側で検証する。別の接続やPJに意図せず続行しない。

受領IDと確保した相対パスを終了まで保持し、片は既存64KiB範囲と受領済み位置を使う。Claudeのメモも宣言順とサイズで個別に転送する。終了要求が受理されたか不明な場合は同じ接続先での確認情報を出し、書込みの初めから再実行しない。アーカイブ成功から登録までに接続が失われた場合は受領済みであることを出す。登録済みの起動argvは案内として保持し、エンジンの起動は利用者の操作とする。

## CLIが実際に使う入口

| 項目 | 固定資料・実装で確認したこと |
|---|---|
| 送信元の確定 | 固定版 `commands/work.ts:29–66` と `idRef.ts` は現在会話と対象を決める。Rust `runtime/http/agents.rs::read_report` は通常ログインのworkspace・pane・runを照合し `status: reported` とengine、session_idを返す。Rustの書き出し契約は同じrun・報告とUUIDを要求し、転送途中にも有効性を再確認する。 |
| 作業先の確定 | 現行 `crates/sodactl/src/machines.rs::remote_read` が利用する `machines/open` の結果を機器一覧と突き合わせ、runtime、profile generation、peer instance、connectionを照合する。選択したBの `state` のworkspaceに設定されたPJパスを使用し、同じscopeのBのWSで物理PJを捕捉する。 |
| 認証とWebSocket | 既存Reqwest `client::http` がCA、Originの基になるURL、HTTP1、リダイレクト・再試行なしを管理する。ロック済み `tungstenite 0.29.0` に `handshake::client::generate_key` と `derive_accept_key`、既存Reqwest 0.13.5 に `Response::upgrade` がある。サブプロトコルは `soda.v1`、実際の `welcome` と接続を検査し、上限付きの現行フレームを読む。 |
| フレームと流量 | `protocol::agent_transfer` は原文最大32MiB、片64KiB、メモ1件64KiBと総512KiB。 `runtime/ws.rs` は片を接続あたり毎秒64件、通常の転送コマンドを毎秒20件に制限する。高速なlocalhostでも32MiBを送れるよう、片要求はこの上限を使って間隔を置く。 |
| たしかめ方 | 固定版 `cliArgs.work.test.ts` は余分な位置引数を拒否し、 `SessionTransfer.test.ts` は実アーカイブ、再開argv、既存の記録を観測する。Rust側は直前の `smoke_agent_install.py` と受領用 `session_pair` を再利用できる。 |
