# 調査 · Linux端末版でペインを右・下へ分割する

- 固定TypeScript `176b20258b2082fa92b70abebc07e08e3023caef` の `docs/tui.md`「キー」は `prefix+v` と `prefix+-` を分割に割り当てる。`packages/tui/src/actions/TuiDispatcher.ts::splitPane` が入力の転送を止めて `pane.split` を発行し、返ったペインへ選択を移す。
- 同ソースの `packages/server/src/session/SessionService.ts::splitPane` はプロジェクト固定位置を優先し、それ以外では分割元の記録されたディレクトリを基準に、設定に応じて実行中の場所も調べる。シェル起動後に元の対象がなくなっていれば作った端末を回収する。
- Rustの `crates/domain/src/operations.rs::Edit::SplitPane` に、新しいUUID、分割位置、ズーム解除とフォーカスがある。`crates/server/src/runtime/panes/topology.rs::apply_change_inner` は既存のPTYを維持し、新規PTYの起動・保存・公開と未公開時の回収を担当する。
- `crates/server/src/runtime/panes/hub.rs::edit_displayed_terminal_tab` と `crates/tui/src/view/tab.rs::display_tab` は、拡大やタブ切替で表示中の対象を照合し、実体の再表示とACKまで入力を止める。分割にはサーバーで新規に割り当てたペインUUIDとrunを返し、この経路で開く。
- 現在のRust版の `crates/domain/src/model.rs::PaneContent::Terminal` は保存されたcwdとシェルを持つ。現行プロジェクト固定位置またはこのcwdを使う。シェルがその場で移動した場所の取得や、TypeScript版の起動場所設定は別の作業とする。
