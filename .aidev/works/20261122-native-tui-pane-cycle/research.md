# 調査 · 現行の端末ペイン巡回

- 固定TypeScript版 `176b20258b2082fa92b70abebc07e08e3023caef` の `packages/client-core/src/keys/bindings.ts`。既定の巡回キーはprefix+Tabとprefix+Shift+Tab。
- 固定版 `packages/tui/src/actions/TuiDispatcher.ts::cyclePane` は現在のタブの分割木を `depthFirstPaneIds` で辿り、端を折り返す。
- Rustの `crates/domain/src/model.rs` は同じ目的の分割木と構成ペインを現在の `SessionDocument` で保持する。現行Rustの通常管理WSの `state_read` と `state_changed` で認証付きの構造を読める。Vueの `web/src/workspace.ts` は構造変更を提供し、状態を置き換える固定版固有経路は使わない。
- 現行の端末クライアント `crates/tui/src/{input,connection,view,interactive}.rs` はペイン・runの入力と描画を束縛する。切替で接続、ACK、投影と入力を新しい所有単位に結び直し、外側TTYの所有と終了操作を維持できる。
