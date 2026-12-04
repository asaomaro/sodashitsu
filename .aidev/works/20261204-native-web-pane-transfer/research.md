# 調査 — Webから端末ペインを別タブへ移す

変更前のRustスナップショット。確認対象は [要件](requirements.md) と [一次照合](primary-notes.md) の現物。以下は静的読解による。

## 調査の問い

- Q1 — Vueが画面の配置・run・入力先・保存済みフォーカスを既存APIで証明できるか。
- Q2 — 通常Webから既存の移動を呼べるか。再接続後に結果をどこまで照合できるか。
- Q3 — 移動後に現行の画面・購読・フォーカスをどう使えるか。

## 判明した事実

- **Q1 — 既存Webの状態は比較材料になるが、単独で同じ `ArrangementScreen` は作れない。** `web/src/protocol.ts:document` の `Document` は元workspace/tab/pane、全layout、共有zoom、端末ID集合、`snapshot.focus` を持つ。最後の値はVueの `selected` とは別物。Rustの `terminal_tab_digest` はlayout・共有zoom・昇順端末ID集合をRustの `serde_json` で直列化してSHA-256にする。Vueの数値・オブジェクトをJSのJSONとして再直列化しても同じバイトになる契約はない。根拠は `crates/domain/src/model.rs:terminal_layout_digest,Layout`、`crates/server/src/runtime/panes/hub.rs:terminal_tab_digest`、`crates/tui/src/connection/tab.rs:arrangement_screen,arrangement_state`。
- **Q1 — 読み取り経路の比較。** 通常HTTP `GET /api/v1/state` とWS `state_read` / `state_changed` の内容は同じ `SessionDocument` で、移動用digest・runがない。HTTP `GET /api/v1/panes/{id}/status` とVueの購読はrunの比較に使えるが、個別取得であり、`Slot::info` の `running` はhandleの有無、移動側 `Slot::active_run` はさらに `stop_pending` と `Handle::accepts_invocation` を見る。WS `graph_screen_read` の `GraphScreen` は所属・kind・runとグラフの情報を返すが、タブのlayout・zoom・saved focusがない。`local_terminal_router` の `initial_terminal_tab` は作成操作、focus/zoom/splitも操作であり、移動のBeginは既に完全な `screen` を要求する。調べた通常・TUIのHTTP登録とWSの `Method` に目的を満たす読み取り入口は見つからなかった。根拠は `crates/server/src/runtime/http.rs:state,pane_status,local_terminal_router,complete_router`、`crates/server/src/runtime/ws.rs:Method,Event::Domain,Method::StateRead,Method::PaneSubscribe`、`crates/protocol/src/graph.rs:GraphScreen,Pane`、`crates/server/src/runtime/panes/hub.rs:Slot::info,Slot::active_run`。
- **Q1 — pane ownerに生成処理がある。** `panes/pane_arrangement.rs:screen,valid_screen` は指定元に端末が存在し、共有zoom時は選択端末が一致することを確認し、可視の稼働runをpane UUID昇順で集める。inputは選択paneのrun、停止選択ではnull。saved focusはsnapshotの値。 `panes/pane_management.rs:observe_terminal_slots` はslotをrefreshしてactive判定を揃える。Vueの `terminalVisible` は通知用のローカルzoom上書きを持つため、共有zoomと一致する画面でのスクリーン比較に使う。Vue側の実際の描画は `WorkspaceSession.vue:hooks.render,paintedNotificationRuns,registerView`、入力ownerは `client.ts:Client.view,Client.input`。
- **Q2 — 通常Webのgrantは適合し、route登録が必要。** `crates/server/src/runtime/http/pane_transfer.rs:manage` は通常session cookie、単一の `soda-connection-id`、normal grant、JSONを使う。 `lifecycle.rs:Clients::connection,ConnectionGrant::is_normal_for,ConnectionGrant::check,ClientLease::drop` がWSの同一session/livenessを支え、bridge secretは外れる。通常Webの `transport.rs:connection` は `http::router`、TUI UDSの `bridge/local_tui.rs` は `local_terminal_router` を使用し、MOVE_PANE_PATHの現物登録は後者にだけある。通常WebクライアントはWS `welcome` のIDを保持し、`Client.http` はsame-origin cookieとbounded bodyを使い、`terminalFiles` / `changeExtension` に同ヘッダーの先例がある。 `Client.localManagementConnection` はUUID・epoch・ready・localを捕捉できる。
- **Q2 — 確定と照合の所有範囲は別。** `crates/server/src/runtime/panes/pane_transfer.rs:source,choice,transfer_inner,transfer_plan` はBeginの元画面を現物と突合し、Prepare/Applyで同一の編集接続を要求する。候補の事前disabledはdomain上の制約で、別workspaceのworktree実体検査はPrepare/Apply。Applyは再計画した値とplanを比較し、保存処理後の検証失敗・grant失効等を `outcome_unknown` にする。Verifyは新しい通常grantでも旧owner UUIDを保持したBefore/Afterをそのまま照合できる。Afterは移動先screenと元・先workspace/slot・saved focusを含むため、適用後の追加変更でも不一致になり得る。 `crates/tui/src/connection/pane_transfer.rs:classify` はHTTP status・reply op・echoの整合を検査し、 `crates/tui/src/view/tab/pane_transfer.rs` はapply不明時にAfterを照合して再送しない。 `view/tab/layout_restore.rs:reconcile_arrangement` は照合と再描画を別々に行う。
- **Q3 — 移動で実体を作り直さない。** `crates/domain/src/operations.rs:Edit::MoveTerminalPane` は既存paneを既存先のfocus右に入れるか予約UUIDのタブへ移し、必要なら元tab/workspaceを閉じて、保存フォーカスを移動先paneへ設定する。 `crates/server/src/runtime/panes/topology.rs:apply_transfer,apply_change_inner` の通常保存・公開を通り、transfer planは `added,removed` が空と検査する。Vueの `WorkspaceSession.vue:items,current,watch(items),choose` はUUIDから最新所属を引くため、選択中ならstate公開で同じUUIDの移動先へ自然に追従する。 `selectWorkspace` は同じUUIDを既に選んでいる場合に早期成功する。 `client.ts:Client.view` は表示集合と入力ownerを更新し、既存entryのrunを保持することがある。レイアウト交換で新しい `PaneView` が描画済みだとは早期成功や同一UUIDだけから断定できない。 `Client.refreshState,refreshGraphPaneStatus`、 `WorkspaceSession.vue:selectGraphPane,registerView,hooks.render` が、現在所属の再読・購読差し替え・現在renderの確認の起点。

## 既存UIとの比較

| 実装 | 開く・確定・取消 | キーとフォーカス |
|---|---|---|
| `web/src/components/AgentForkDialog.vue:keyboard,ownsFocus` と `WorkspaceSession.vue:closeFork` | `showModal`、独立した確定と閉じる、親が最新ownerを判定 | タイトルへ初期focus、Tabを循環、変換中のEscapeを抑止、キー・paste・wheelの伝播を停止。閉じた後は扱う画面とfocusを確認して起点へ戻す |
| `WorkspaceSession.vue:openModal,closeModal,confirm` | 操作ダイアログのフォーム、危険操作は取消へ初期focus、処理中の表示あり | 起点が無ければ `focusUI`、遅い応答のfocusは選択・focus revisionで制御 |
| `web/src/components/LocalGraph.vue:onMounted` と `WorkspaceSession.vue:selectGraphPane,closeGraph` | `showModal`、Escapeと閉じる、選択時に所属を再読 | 初期focusは更新。成功後は正確な場所を再確認して端末または見出しへ。失敗時は更新に戻す |

外部UI規範は [一次照合](primary-notes.md) のAPG・MDN確認を参照する。

## Designへの申し送りと実装アンカー

- 通常Linux HTTPに既存 `MOVE_PANE_PATH` を追加するアンカーは `http.rs:router,local_terminal_router,receive_body,admit`。既存の認証・origin・size制限を経由し、同じmove handler/ownerを使う。通常Webの追加は、TUI専用の他ルートをまとめて公開する必要がない。
- 最小追加案は `/api/v1/terminal/move-pane/screen` の読み取り専用処理。 `http/pane_transfer.rs:manage` と同じnormal grantを使用し、pane ownerの `screen` と `observe_terminal_slots` で整合した画面を作る。Rustのdigest以外について、捕捉したlayout（構造値）、zoom、端末ID、既知の可視run、選択pane/input、saved focusと突合する。サーバーに期待値を渡して比較する形、または応答でcanonical構造を返してWebで比較する形がある。IDだけで現状を採り直す形は古い描画を検出できない。独立したreadは既存 `TransferRequest` にvariantを足す案と比べてTUIの分岐を増やさず、通常stateへ全タブdigestを足す案と比べて一般stateの形を保てる。読み取り観測は元タブに限定可能。アンカーは `crates/protocol/src/local_tui.rs:ArrangementScreen,TransferRequest`、 `panes/mod.rs:Operation`、`panes/hub.rs:State`、`panes/pane_arrangement.rs:screen`。
- Vueは `Client.localManagementConnection,http` 周辺で単発のBegin/Prepare/Apply/Verifyをつなぎ、`WorkspaceSession.vue` の端末toolbarと `otherDialogOpen,inputBlocked` に接続する。出入りで選択・focus・接続を捕捉し、元画面一致は確定の送信前、送り先の正確な所属/runとfresh paintの確認は送信後に行う。通常の `refreshState` とview経路を利用し、必要な移動pane entryだけを再購読する。見た目の見出し/取消/確定と入力遮断には既存のmodalパターンを使う。 `Client.discardInput` は未送信入力の破棄に使える。HTML dialogの閉鎖は送信済みapplyの取消に使わない。
- 送信後に応答が読めない場合はplanを同じWebセッションの照合に保持し、別epochではVerifyと状態読み取りだけを許す。After不一致は過去の適用有無を確定しない。結果の分類と端末へのfocusは別に判定し、別の選択・閉じたフォーム・別のログインへ遅い返答を引き継がない。TUI・domain・保存方法・graph操作は既存経路を参照し、差分検証は新しい通常Webの入口、状態照合、移動のUIと入力の再開を中心にする。
