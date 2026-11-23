# 調査 · Linux端末で同じワークスペースのタブへ移る

- 固定TypeScript `176b20258b2082fa92b70abebc07e08e3023caef` の `docs/tui.md`「キー」は `prefix+n`、`prefix+p`、`prefix+1..9` を次／前／番号のタブに割り当てる。操作とUI状態の土台は `packages/tui/src/actions/TuiDispatcher.ts`。ワークスペース番号は同ファイルの別の操作なので、同じタブ切替と区別する。
- Rust `crates/tui/src/connection/tab.rs::TabSelection` は現在の保存済みレイアウトからタブUUID、ズーム、端末順、対象runを解決する。 `view/tab.rs` は同じ外側端末のまま再接続し、全画面の描画・ACKまで入力を抑える。現在のタブの構造と購読先のrunを固定する仕組みを使える。
- Rust `crates/server/src/runtime/http.rs::state` から、同じ認証と同じUnixソケットで現在の文書を得られる。固定UUIDでタブを開く実装はすでにある。指定先を取得した後も、最初の投影と確認が対象のタブ・ワークスペース・runに対応することを確認する。

- `TuiDispatcher.ts::tabDelta` は順序を循環させ、`tabIndex` はインデックス1から選ぶ。`switchToTab` がモデルを更新してサーバーのタブフォーカスも更新する。Rustは `crates/domain/src/operations.rs::Edit::FocusPane` と `crates/server/src/runtime/http.rs::workspace_operation` で、対象ペインと所属タブ・workspaceのフォーカスを通常の状態として確定する。
- `crates/tui/src/connection/tab.rs::Endpoint::open_tab` は新しい管理WSで `state_read` を既に行う。元タブを起点とする相対選択でもこのスナップショットと同じ接続を使える。
