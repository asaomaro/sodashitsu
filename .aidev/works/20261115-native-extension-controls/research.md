# 調査: 拡張の画面管理と保存

## 調査の問い
- Q1: 固定true等を使わず実在する画面接続を認可できるか。
- Q2: 既存controllerの有効状態/承認/失効と保存結果の所有・型は何か。
- Q3: Vueの現在HTTP、dialog/focus、実browser試験へどう接続できるか。

## 判明した事実（変更前）
- F1: `runtime/lifecycle.rs::Clients::register`は認証済みnative WebSocketごとにUUIDとsession verifierを登録し、ClientLease Dropで削除する。ConnectionGrant::checkはRunning、同session、未cancel、AuthService.verify_sessionを再検査する。`http.rs::pane_action`はSoda-Connection-Idを使って実grantを得てeffect ownerへ渡す。`ws.rs::run`のwelcomeはconnection_idを返す。現在のnative WSは画面/端末観測の経路で、CLIのstateless HTTPと別。悪意あるOS同一userや盗まれた完全ユーザー資格情報からの画面偽装を防ぐOS sandboxではない。
- F2: `controller/ports.rs::Ports::is_screen`はdefault false。`controller/actions.rs::Controller::screen`は永続変更前にPorts判定を呼ぶ。runtime製品は現在NoServicesをそのまま使い、画面権限を供給していない。NoServicesの機能通知/handleはread-only2要求とunsupported。
- F3: `Controller::{set_enabled,decide,revoke}`（actions.rs）はscreenを必須とする同期入口。set_enabledはknown keyのdisabled状態を保存し、falseで直ちにisolate。decideはproject/PendingまたはDenied/current digest一致を検査。revokeはroot/idの保存判断を削除して同じ対象をisolate。承認と有効状態は別。登録自身enabled=falseならdisabled stateを解除しても起動しない（`reconcile.rs::desired`）。
- F4: `actions.rs::start_write_checked`はRegistry.admit_writeのepoch/現在snapshot/単一write予約の下でstoreを開始し、WriteTicketを返す前に独立trackerをspawnする。ticket.waitのcaller取消はwriteを取消さない。追跡taskが確定/settlementの実完了後にpendingとgateを解放し、maintenanceを要求する。`model.rs::Registry::stop_cut`はwrite取消intentを捕捉する。既存server runtimeのdrainはIO実完了までleaseを保持する（前leaf669c513）。
- F5: `WriteProgress`はRunning/Uncertain/Finished(StoreResult<WriteReport>)/Cancelled(Settlement)/TimedOut(Settlement)。WriteReportはchangedのみ。`store/mod.rs::StoreError`は保存失敗/Busy/不正・読込不能/上限等の固定分類。persist::Error/SettlementのeffectはNone/Unknown/Replacedでcleanup_incompleteもある。単一boolに潰すと結果が失われる（actions.rs、store/mod.rs、persist/error.rs、operation.rs::Settlement）。
- F6: `Controller::registrations`はDesired（entry/key/digest/scope/root/config_path/decision/disabled_by_user/group_writable）をcloneして返す。snapshotのViewはkey/decision/state/failures/run_id/digest/last_exitだけ。両方別々のmutex取得なので同時結果の一致を推測できない（runtime.rs::registrations/snapshot）。Entry.to_valueは全current登録を返す（registration/mod.rs）。現在scope/digest/current entryは既に型とbounded codecを持つ。
- F7: `runtime/extensions.rs::Host`はqueue8/再認証/Controller所有/停止回収と同期view、Operation Reload/Restart/Logを提供する。Logはpublishせず、domain watch/明示管理だけで反映。現在HTTPは認証sessionだけで管理し、永続変更APIはまだない（http.rs::extension_operation）。Host側にticket履歴はなく、Controller.pending_writeは現在1件のみ。
- F8: `web/src/client.ts::Client`はprivate connection/epochをwelcomeから所有し、pane stop/resizeのfenceがConnection-Idを設定する。requireReadyとepoch検査で古いcontextを拒否する。httpは12秒deadline、同origin credentials、strict UTF8、**response64KiB**、読取cancel Promise対応、HTTP400/401/403/404/409/413/429を固定OperationErrorへ変換し、他のmutation失敗はoutcome_unknown。server log上限200×4096bytesは64KiBより大きく、管理読取で同じ小さい上限を無条件再利用できない。
- F9: `web/src/App.vue`はnative dialog.showModal/closeを使い、opener・selection/focus revision・pendingを所有する。queued close eventでは現在dialog.openを確かめる（dialogClosed）。terminal blocked/PaneLayout disabledは現在workspace modal/pendingと接続している。新管理画面にもこの入力境界が必要。新機能用のdialogやresult状態は未実装。
- F10: `web/tests/browser.spec.ts`のHarnessは隔離state/port/Node childでserverを起こし、GET埋込app.jsとそのworktreeのdistのbytesを必ず照合する。DOM/ブラウザ送受信frames/focus、390px、late結果等を実browserで検証している。実Node/Rust拡張fixtureと明示test-supportのHTTP試験は前leafの`server/tests/extension_runtime*`と`fixtures/process/server-extension.mjs`にある。

## UI規範の一次確認
- [WAI-ARIA APG Modal Dialog](https://www.w3.org/WAI/ARIA/apg/patterns/dialog-modal/): 開くと内部へfocus、Tab/Shift+Tabは内部循環、Escapeで閉じる。閉じた後は原則opener、消滅時は論理的な代替へ。長い構造化本文は先頭見出し等へfocusし、安易なaria-describedby一括読上げを避ける。取り返しにくい確認は非破壊操作を初期focus候補にする。rootが原文を確認。
- [HTML Standard 4.11.4 dialog](https://html.spec.whatwg.org/multipage/interactive-elements.html#the-dialog-element): showModalで最前面modal、closeで終了。open属性を直接外す方法はclose eventやdocument blockedに問題がある。dialog自体にtabindexを付けず、操作対象/本文へ明示focusする。長文は内部のscroll領域へ置く。rootが原文を確認。
- 現在のApp native dialog（F9）はshowModal/closeとrevision保護を使用する。APGのinteractionに合わせるため、追加UIもこのprimitiveを維持し、一覧→詳細/確認の段階表示と明示focusを設計へ渡す。独自focus trapライブラリを増やす必要はない。HTML標準とAPGに本件での矛盾は見つかっていない。

## 影響範囲 / 実装アンカー
- A1: `crates/server/src/runtime/lifecycle.rs::{Clients,ConnectionGrant}` — live registry/session結線。`http.rs::pane_action`が既存fenceの例。
- A2: `crates/extension-host/src/controller/{ports,actions,runtime}.rs` — screen adapter、metadata/current候補とticket。`store/mod.rs` / `persist/error.rs`は結果の分類。
- A3: `crates/server/src/runtime/extensions.rs::{Host,Operation,run,Guard,drain}` — queue/actor認証、ticket履歴/結果公開と全owner終了。必要なら管理専用submoduleを切る。
- A4: `runtime/http.rs::{extensions,extension_operation,admit}` — 現在API入力・共通境界。
- A5: `web/src/client.ts::{http,requireReady,fence}` / 新規extensions typed module — capability/header/epoch、明示のresponse上限と取消。
- A6: `web/src/App.vue::{dialogClosed,closeModal,client,template}` / 新規ExtensionManager.vue — opener/blocked連動、dialog内部の段階表示と結果所有。style.cssと既存button/native表部品を利用。
- A7: `server/tests/extension_runtime*`、`web/tests/browser.spec.ts`/新規管理spec・fixtures、`scripts/smoke --extensions/--web`と18恒久入口 — source不変の外部worktree検証。

## 実現性 / リスク
現在のsession-bound ConnectionGrantとcontroller screen/write trackerで実現可能。screenとはnative画面接続capabilityの境界であり、HTTP Originや自己申告文字列だけでhumanを証明するものではない。ファイルの手動変更はuser設定自体の権限で、project承認は常に全内容/rootのdigestへ限定される。古い候補/切断/保存確定前後、一覧と候補の非原子的なjoin、64KiB readerとlogの容量差が主なリスク。

## 実装時の注意
- NoServices.is_screenを常時trueにしない。永続変更のactorは実ConnectionGrantをdequeueで確認し、coreへ渡すIDもそのgrantから得る。
- accepted write ticketはread待機取消やUI closeで捨てず、履歴の容量/期限を決める。coreの独立trackerやstop intentを置き換えない。
- 設定のenabled=falseとuser disabled、project pending/deniedを混同しない。有効化を承認と表示しない。
- UIの遅い結果/queued close/原opener消滅を既存workspaceと同じ水準で保護し、操作結果確認中も画面を閉じることと取消成立を区別する。
- 元repo/固定参照/実state不変更、root一次ソース照合、独立contextは点検だけ。

## designへの申し送り
実live grantを用いる永続操作、全登録候補の確認、bounded ticket結果journalと失効/IO所有、現在の小さいHTTP readerに対する明示的管理response上限、native modalのfocus/入力境界を設計で確定する。UI/full機能や親T7/T13を本leafだけで完了としない。
