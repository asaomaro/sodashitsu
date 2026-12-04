# 一次照合（root直読）

固定TS `/workspaces/sodashitsu-main-live-assistant-agents` HEAD 176b20258b2082fa92b70abebc07e08e3023caef、参照のみ。

- `packages/web/src/components/PaneFrame.vue` DropHit/onNamePointerUp: ラベルdrag→tabまたはworkspaceへdrop、ActionDispatcherへ委譲。同tabのレイアウト操作とは別。
- `packages/web/src/actions/ActionDispatcher.ts:1056` movePaneToTab/1092 movePaneToNewTab: 成功応答を待ってview/focusを追う。待機中に別viewへ移った場合は追わない。別worktreeは拒否。旧版lenient処理は移植しない。
- `packages/server/src/surface/methods/pane.ts:126–151`: pane.move_to_tab/new_tab はSessionServiceへ渡す。
- `packages/server/src/session/SessionModel.ts:955–1025`: 同一tabは拒否、既存tabのfocus右へ挿入、newtabは既存paneを移す。sourceが空ならtab/workspace閉鎖、global focusは閉鎖後に移動先へ設定。
- `packages/server/src/session/SessionService.ts:1289–1350`: moved pane/target layout/source layoutまたは閉鎖イベントを配信し保存。process終了・新規pane作成ではない。

Rust現物 main faef32f0:
- `crates/protocol/src/local_tui.rs`: MOVE_PANE_PATH/ArrangementScreen/TransferRequest/TransferResult/TransferPlan/TransferExpected。Begin→Prepare→Apply、Before/After verify、接続UUIDとdigestを含む既存契約。
- `crates/server/src/runtime/http/pane_transfer.rs`: 通常session cookie + soda-connection-id、normal ConnectionGrantが必要。TUIだけの許可ではない。拒否のHTTP分類とOutcomeUnknown。
- `crates/server/src/runtime/panes/pane_transfer.rs` source/transfer_inner/transfer_plan: source選択・全visible run・input・layout・saved focusを照合、prepare/applyのconnection owner一致、apply前のscope/worktree identity再検査。Beginはcandidate一覧、Prepareはcloses_tab/workspaceとAfterを返す。適用後はprocess再起動せずlayout/focus/persistenceを既存経路で更新。
- `crates/tui/src/connection/pane_transfer.rs` および `view/tab/pane_transfer.rs` は既存のTUI操作。受入work `20261129-native-tui-pane-transfer`。
- `web/src/client.ts` と `components/WorkspaceSession.vue` をmove/transfer検索し、現在のVueにmove-pane HTTP入口なし。graph-placementは座標配置で、実体ペイン移動ではない。

Web画面証明の生成方法と既存screen read APIは未確定。researchで内部コードを調査する。実行/外部照合はroot、authorはRust内部の読取りと文書のみ。

## UI規範（root、2026-12-04 UTC確認）
- [WAI-ARIA APG modal dialog](https://www.w3.org/WAI/ARIA/apg/patterns/dialog-modal/): modal内部へfocus、Tab/Shift+Tabは内部循環、Escapeと可視close、終了時は起点または妥当な次の作業へfocus。
- [MDN dialog](https://developer.mozilla.org/en-US/docs/Web/HTML/Reference/Elements/dialog): showModalで背景inert。open属性だけの表示はnon-modal。閉じる操作と送信の作用を分ける。
- fixed TS ActionDispatcherはdrag確定→応答後view followだが、待機中のview変更を追わない。Nativeは既存のmodal選択/確認と同じscreen/connection照合でこの意味を保つ。
- 新たな外部UIライブラリは不要。現在のVue dialogパターンを内部調査で比較し、キーボード完結とPTY入力遮断を含める。

## 到達経路の補足（root直読）
`runtime/http.rs:1038` MOVE_PANE_PATH登録はlocal_terminal_routerのみ。`transport.rs:174`通常TCPはrouter、`bridge/local_tui.rs:170`UDSはlocal_terminal_routerを使う。normal grantをhandlerが許すこととWebからrouteに到達できることは別。Webへの最小登録変更が必要であり、未公開の他TUIルートをまとめて公開しない。rootはreceive_bodyのmove-pane上限指定も確認した。
