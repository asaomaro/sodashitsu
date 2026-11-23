# 調査 · Linux端末版で選択ペインを拡大・復帰する

- 固定TypeScript `176b20258b2082fa92b70abebc07e08e3023caef` の `docs/tui.md`「キー」は `prefix+z` を拡大表示に割り当てる。`packages/tui/src/actions/TuiDispatcher.ts::zoomPane` が選択中のpane IDに対して拡大を反転する。
- Rust `crates/domain/src/operations.rs::Edit::ZoomPane` に現在選択の拡大・復帰がある。状態文書の `Tab.zoomed_pane_id` と分割は `crates/tui/src/connection/tab.rs::TabSelection`、`crates/tui/src/tab_layout.rs::arrange` に既に反映される。
- 稼働する全端末とズーム、配置を照合してから同じサーバーactor内で状態を変更する実装が `crates/server/src/runtime/panes/hub.rs::focus_terminal_tab` にある。ユーザー自身の操作で配置を変える場合も、同じ対象照合と既存のZoomPaneを共有できる。
- `crates/tui/src/view/tab.rs` のタブ切替は、古い送信を抑え、次の表示すべての確認・描画・ACKを待つ。自分で拡大状態を変えた結果だけに結び付けるため、サーバーの成功応答を受けて同じタブを読み直し、変更後の選択・配置と同じrunを照合する。
