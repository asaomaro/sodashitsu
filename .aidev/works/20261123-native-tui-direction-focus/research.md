# 調査 · Linux端末版で隣のペインを選ぶ

- 固定TypeScript `176b20258b2082fa92b70abebc07e08e3023caef` の `docs/tui.md` のキーと `packages/tui/src/actions/TuiDispatcher.ts::focusDir` は、隣を算出してからすぐに表示側のフォーカスを移し、サーバーにも通知する。
- 同版 `packages/client-core/src/layout/layoutOrder.ts::neighborPaneId` は、同じ軸で反対側へ移れる最も近い祖先を選び、その側の最初の葉を使う。Rustは既存の `Layout` とペインの表示・稼働集合を用い、入力できない葉を省く。
- Rustの `crates/tui/src/navigation.rs::collect` に同じ分割木の前順がある。`crates/tui/src/view/tab.rs::focus_next` は切替時の画像処理とローカル描画を扱い、`finish_switch` は新しい画面とフォーカスを確定する。
- Rustの `crates/server/src/runtime/panes/hub.rs::edit_displayed_terminal_tab` は通常のFocusPaneを行う前に表示の配置、見えているrunと管理接続の資格を照合できる。既存の私有フォーカス保存を利用し、別のサーバー操作を加える必要はない。
