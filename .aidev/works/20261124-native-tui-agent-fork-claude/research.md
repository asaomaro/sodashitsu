# 調査 · 端末版の会話分岐

- 固定TypeScript `176b20258b2082fa92b70abebc07e08e3023caef` の `packages/tui/src/modes/AgentForkDialog.ts` は表示したペインの事前照会、Enterで一回の明示確定、Escでの未送信取消、起動を確認した子へのフォーカスを行う。`modes/ContextMenu.ts` と `actions/TuiDispatcher.ts` がそれをペイン操作から開く。
- 現行Rustの `crates/tui/src/input.rs` は既存の `Ctrl+B` で端末アクションとペイン入力を分け、`Overlay` で端末へ出すキーを遮断する。確認用の `F` は既存のprefixアクションと重複しない。
- `crates/tui/src/view/tab.rs` は待機一覧や質問の画面、選択の確定、子の画面への移動を持つ。 `crates/tui/src/connection/tab.rs` で作業先とペインの接続を扱う。 `connection.rs` の `Endpoint::open_socket` は通常管理のloopbackと、Linuxの所有確認済みローカルソケットへ接続する。分岐の管理要求と既存の描画・キーのソケットを分けられる。
- 実装済みの `crates/management-client/src/lib.rs` は認証済み管理ソケットと期限付き送信、既知の未送信・サーバーによる拒否・結果不明の判定を共有する。 `crates/sodactl/src/agent_fork/wire.rs` の開始結果と状況の厳密な解釈をRustの端末版でも共用できる。
- `crates/server/src/runtime/ws/history.rs` の `submit` は分岐を通常管理接続に制限する。 `auth/state.rs` の `with_current_session_owners` は通常資格と所有確認済みの端末版ローカル資格を照合できる。実際に独立した管理ソケットから使えることを配布版の試験で確認する。
