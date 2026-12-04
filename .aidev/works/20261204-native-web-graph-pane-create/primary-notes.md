# root一次照合

固定TS参照: `/workspaces/sodashitsu-main-live-assistant-agents`、HEAD `176b20258b2082fa92b70abebc07e08e3023caef`。元repo/固定参照/稼働サービスは読取りのみ。前workのD3と親T13.03.other-controlsの実在機能を継続する。

- P1: rootがTS `packages/web/src/components/graph/GraphAddForm.vue` のscript/templateを直読。囲い/toolbarから追加を開き、shellまたはinstalled kind、担当名（空なら自動）、選択した監督役へ線を結ぶかを選ぶ。任意実行パス/コマンド入力はない。取消/Esc/外側クリック、フォーム内Tabとキー伝播の分離がある。
- P2: rootが同dir `addPane.ts` 全文を直読。workspaceのactive tab/最後のfocus paneを基点に分割→新pane/ノードを待つ→種類/名前/空argsでagent.start→任意supervise線。pane作成後の失敗は作成済みIDを保持し、再分割せず既存paneの起動をやり直す。担当名はkindに連番を付けて既存名と区別する。TSのshell busyに対する再送やクライアントの時計/所有の実装を無批判に移植せず、Rust currentの結果所有を用いる。
- P3: rootがNative `crates/protocol/src/graph_pane.rs` と `server/runtime/operator_requests/graph.rs::GraphJob::prepare` を直読。既存TUIからのoptions/add/receipt/continueと固定23種、候補の対象stamp、作成/起動/監督と確定失敗の継続がある。AddRequest.nameは現在のpane表示名であり、TSフォームのagent instance名とは区別が必要。既存のcurrent名前予約/観測確定との接続はresearchで調べる。
- P4: rootがNative `web/src/components/LocalGraph.vue` のprops/emitsと `GraphLinksPanel.vue` のconnection contractを直読。グラフは既存のdialog、配置/線/履歴/監督設定とpane選択へ接続されているが、graph_pane options/add呼出しや新規作成フォームはない。既存の通信・対象世代・フォーカス・入力境界へ接続し、別の所有者/汎用検証基盤を増やさない。

- P5: rootが `agents/names.rs::reserve_start/start_candidate/bind_start/StartReservation` と `ws/agent_keys.rs::NameLease` を直読。現在の名前予約は具体的なpane/run・ConnectionGrant・NameBindingRunを保持し、名前の全体占有と期限を同じMutex内で検査する。WSのNameLeaseを落とすとpending予約を閉じる。そのままGraphJobへ流用して「画面を閉じても確定した処理を保持」を満たすとは扱わない。
- P6: rootが `panes/hub.rs::refresh_graph_owners/refresh_graph_sampling/graph_sample` と `panes/agent_names.rs::refresh_graph_names` を直読。既存のgraph samplingは配信のowner/対象へ絞られ、名前のrefreshは既にboundな行をたどる。新規の未監督担当へ初期名を付けるために、通常画面を開き直すだけで自動的に進むと仮定しない。既存の有界observeとaccepted graph jobの所有の範囲で初回の確定を進める設計が必要。
- P7: rootが `WorkspaceSession.vue::graphLinkConnection` と `client.ts::graphRequest/control` を直読。現在のgraph connectionは表示中のgraphOpenとapp世代に結び付けたcurrent callbackで結果を適用する。追加を受理した後の参照token/既知結果までLocalGraphの閉鎖で消してよいわけではない。通常のrequest送出・送出後不明・再接続の境界と、UIの描画世代を分けて既存のownerへ結線する。

- P8: rootが `panes/operator_jobs.rs::graph_operator_supervise` と `operator_requests/graph.rs::Ledger::receipt`、`caller.rs::CallerGrant` を直読。監督の対象はpane UUIDで、保存前に現在のterminal集合と既存線を確認する。特定の監督担当のrun/UUIDを固定する要求ではない。receiptはboot/operationとCallerGrantのログインownerで照合し、同じcookieの新接続でも読める。NotFoundは未受理を証明せず、再起動/別owner/期限切れにもなり得る。
- P9: rootが [WAI-ARIA APGのmodal dialog](https://www.w3.org/WAI/ARIA/apg/patterns/dialog-modal/) と [MDN dialog](https://developer.mozilla.org/en-US/docs/Web/HTML/Reference/Elements/dialog) の操作・focusの節を開いて確認した。Tab循環、内部への初期focus、Escape/可視の閉じるボタン、終了後の妥当な起点への復帰を基本にする。HTML showModalは背景をinertにし、TSのnon-modal表面と同じ外側クリック動作を無条件には適用しない。Nativeの既存グラフ内のフォーム/確認の慣例に合わせ、送信後の閉鎖と処理の取消を混同しない。

- P10: T2着手準備でrootが `client.ts::clear/appGeneration/logout` と `WorkspaceSession.vue` のphase hookを直読。appGenerationは認証専用でなく物理WSのepochそのもので、通常の再接続でも増える。保持する操作記録の寿命をこのepochやreadyへ固定しない。要求ごとの物理接続と表示世代は従来どおり照合し、auth_required・セッション破棄と通常のreconnecting/offlineを区別する。P7の具体化であり、新しい対象探索や機能追加ではない。
