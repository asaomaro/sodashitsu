# root一次照合：通常ローカルのPJ作業

固定TS `/workspaces/sodashitsu-main-live-assistant-agents` HEAD176b20258b2082fa92b70abebc07e08e3023caefをread-onlyで直読。現行Rustはmain f684ddc6から分岐、requirements eda140e0時点で製品ソース不変更。外部情報・実state・稼働サービスは使用していない。

## 直接読んだ根拠

- P1 TS `docs/workspace-tools.md`「端末版」、`packages/tui/src/modes/WorkspaceDialog.ts::{call,refresh,read,dirty,save,handleKey,handlePaste}`：PJを初期workspaceId/folderと照合、一覧→read、検索→line、相対path入力、eで編集、Ctrl+S保存、Escで閲覧/破棄。上下行で同じ列を維持、Enterでsplit、行頭Backspace/行末Deleteでjoin。文字配列はcode point、初読のCRLF有無からeolを選ぶ。通常TextInputはTABを含む入力制御を除去/置換し、pasteはCRLFをLFへ揃えてから行分割する。これをRustの原文保存にそのままコピーしない。
- P2 TS `packages/tui/src/modes/TextInput.ts::{handleKey,insert,view}`：左右/Home/End/Backspace/Deleteとreadline系、幅を計算してカーソルを可視にする。`insert`はCR/LF/TABを空白化し制御を除去するフォーム部品。既存本文を無編集で渡す経路のモデルには使えない。
- P3 Rust `web/src/file-operations.ts::FileOperations`：一draftと有界な既知save、leaseのgeneration/epoch/scope/workspace/projectで判定。save送出前にdocument.attemptedとIDを固定し、not_sent/rejected/unknown/knownを区別。receiptのID/path/hash/状態退行を検証。checkは同じdocument_idで結果のみ再照会、再送なし。PJ変化後の結果表示と現行保存権限は別。readbackは別document_idを要求し外部変化時draftを保つ。
- P4 Rust `web/src/components/WorkspaceFiles.vue::{ask,close,back,openFile,keyboard,check}`：未保存破棄の初期focusは「編集を続ける」、Ctrl+S、Esc、明示再読込と結果照会、閉じても既知saveを残す。検索一致行へreveal。HTMLとして本文を実行しない。
- P5 `crates/workspace-files/src/{requests,replies,status,limits,values}.rs`：scope(workspace_id)→list/read/search(scope_id)→save/status(document_id)。ReadReplyはpath/text/version/writable/expiry、textのSHAとversionも検証。WriteStatusはstate/effect/cleanup/error/versionを別に検証。512KiB、通常16KiB、large3MiB+16KiB、一覧2000/名前128KiB、検索100/訪問5000/深さ24、scope/document TTL15分、read5秒/write10秒、IO2/queue8/write1。型のparse/newを再利用する。
- P6 `crates/server/src/runtime/http/files.rs::{routes,preflight,caller}`：通常sessionのPOST6操作、files APIはWS grantを要求しない。Git四読取りも同namespaceに別route。`files/mod.rs::status`は同じ認証ownerの記録を返し、現PJと別に照会できる。
- P7 `crates/server/src/runtime/files/write.rs::{save_before,settle_write}`：保存文書IDはIdleの時一度だけQueuedにし、別textで再送しても既存statusのみ。受理後のjobはbrokerが所有、現在PJ/権限検査と置換後のsettlementを分ける。クライアントの画面終了で確定処理を忘れない。
- P8 `crates/apps/src/api.rs::{ConfigChange::SetProject,ConfigRequest}`、`server/runtime/http/apps.rs::{viewer,catalog,change,operation}`、`server/runtime/apps/control.rs::{change,config_operation}`：catalog/operationはPOST1024bytes、changeはConfigRequest。実sessionと生きた同sessionのConnectionGrantが必要。operation UUID/expected_revision/change、SetProjectはworkspace_id/project_dir Option。HTTP change202、operation200。journalは同IDの既知結果を再作成せず返す。fake connection IDやcookieだけへの権限緩和は不要。
- P9 `crates/server/src/runtime/http.rs::{WorkspaceInput,workspace_input,create_workspace,workspace_operation,remove_workspace}`：通常sessionの既存APIにcreate(cwd/shell)/Edit(rename)/deleteがある。専用のterminal workspace管理APIは別にconnection grantとfocus/digestのinspect→confirmがある（`http/workspace_management.rs`、`protocol/local_tui.rs:476`）。CLI設計で混同しない。通常APIの不明応答をcreate再送で解消しない。
- P10 `crates/tui/src/connection/git.rs::{git_http,verify_git_run}` と `view/tab/git.rs::{fetch,show_git}`：現在local/SSH capability、有限HTTPbodyとdriverはcaller futureが所有、PJ/runを前後検証。画面はrequest世代とproject_generation/physical epoch/scope、準備済みイベントを優先処理する。閉鎖は新しいtab接続で元runを照合して復帰。新しいlocal file操作をSSHへ暗黙fallbackさせない。
- P11 `crates/tui/src/view/tab.rs::{pause_for_overlay,write_overlay,paused_overlay_event,resume_paused_tab}`：projection pause/入力suspend/外側pending_inputの世代、heartbeat/resize/管理イベント、再描画とACKの既存境界。`connection/tab.rs::management_connection_id`は実welcomeから得たIDを保持。PJ変化はMetadataChanged/project_generationで分かる。
- P12 `crates/tui/src/input.rs::route_key`：f=ファイル送信、F=fork、G=Git、S=schedule等は使用中。新しいファイル画面のキーは既存割当全体から選ぶ。`view/tab/schedule.rs::input`はpasteのCR正規化・制御除去と16KiBであり本文editorへ無条件転用しない。
- P13 `crates/sodactl/src/{client,machines,ws_client}.rs`：Server::connectは現SODA_SESSIONと検証URL/TLS、Server::requestはcookieを付ける。既存Socketは検証したwelcome.connection_idを読み捨てておりgetterがない（`management-client/src/lib.rs::Socket::from_websocket`）。PJ設定の実grantのため、この実IDを保持・公開する局所拡張の検討が必要。任意のID生成や認可の置換をしない。通常work file/gitはproject_readへ分岐し担当専用、別の通常入口を設計する。
- P14 両crate Cargo.tomlにはworkspace-files既存依存、TUIはhyper、CLIはreqwest。TUIにapps依存はないがworkspace既存crateは利用可能。新しいJS実行基盤・registry依存・サーバー独自FS/Git実装は不要。

## UIパターン照合

TS WorkspaceDialogは一覧/閲覧/編集と二度Esc破棄。現行Rust Vueは明示破棄confirm・初期「続ける」と結果の手動照会。現行Rust Git TUIはEscの階層戻り・pause/ACK復帰。通常操作の形と行移動はTSを参照し、未保存/不明結果の扱いは現行Rustの文書ID所有を優先する。表示safe化で原文を変更しない。具体的なキーと編集/保存/閉じるstateはdesignへ渡す。

## 未解消 / design前に詰める点

実management ID getterとWSを保持する間のイベント処理、app catalog/operationの厳格な応答照合・bounded未知結果、CLIのID/context出力と終了コード、原文と表示を分けた最小編集器の費用、TUI draft/resultの有界な保持と所有、正式入口と関連回帰の既存fixture。これらの実装形はdesignで選ぶ。新しいサーバー権限や一般IDEを先に増やさない。

## 追加一次照合

- P15 `files/scope.rs::Binding/with_binding` と `panes/source/workspaces.rs::next`：scopeはworkspace/project文字列だけでなくproject-only epochに束縛される。A→B→Aでもepochが変わり、無関係なfocus/layoutでは維持する。statusは当該認証ownerだけを確認。ReadReply/WriteStatusにはworkspace/scopeは含まれないため、CLI saveへ任意workspaceを添えて検証済みと主張してはいけない。通常読込はworkspace→scopeの証拠とdocIDを出し、save/statusはその明示docIDを対象にする構文が既存契約に沿う。原文と別のworkspace/pathへ書換えるflagは不要。
- P16 `management-client/src/lib.rs::{next_state,wait_closed_observe,next_text}`：最後のRPC後、同じ物理WSのstate/Pingを処理しながら閉鎖を待てる。Pingはflushされる。bounded HTTP futureとこのownerをraceし、完了後に新しいRPCへ再利用する想定のAPIではない。`Signals::handle_outer`はkeyboard quitをExit::Quitとして返すだけで、不可逆stop flagを立てない。dirty editorはこのQuitを確認へ変換できる。Signalは別の終了理由。
- P17 `panes/hub.rs::Operation::Remove` はhandle.stopの後にobservingでBusyを返し得るので、汎用DELETEのBusyを無効果と分類しない。既存 `/api/v1/workspace-operations` は `domain::Edit::CloseWorkspace` も受け、`panes/topology.rs::edit` の plan/apply_change_reportを通る。これをCLIの明示対象・確認付き終了に使う選択肢があり、新しいloopでDELETEを繰り返す必要はない。apply_change_innerの後半の実回収はまだ未読なので具体的な全完了保証はdesign前に追読する。

- P18 追加追読で`topology.rs::apply_change_inner:179–210`もstop後にobservingならBusyを返すと確認。P17のPOST案は同じdispatchに揃う利点のみであり、stop-before-Busyを避ける経路ではない。`owner.rs::Handle::observing`→`owner/observation.rs::Activity::active`はatomicのIO受付bitであり、単なるPTY稼働中の意味ではない。新CLIはこのBusyを全く無効果と決めず、状態確認と新たな明示操作へ案内する。自動でcloseを反復しない。
- P19 `management-client::wait_closed_observe`のPing flush/通知処理、`Viewer::can_reconnect`のoverlay/projection/input guardを追読確認。modal中の切断は新機能で有界なdraft/resultを退避して既存の安全な再選択/復帰に結線する必要がある。`Signals::handle_outer`のExit::Quitは確認へ変換できる。
- P20 `input.rs::Paste::push:938–983`の根拠訂正。bare ESCを常に削除するとの調査補助の示唆は誤り。ESCは終端候補に保持し、次の不一致byteでheld ESCをpayloadへ戻す（ESC+x、ESC+ESCの静的追跡を確認）。既存decoderをこの理由だけで書き直さない。終端framingと上限の契約を維持し、新overlayのpaste容量は必要なら明示追加する。A6の7script/3Webspecの実在もrootが照合済み。

- P21 design補助の新アンカーをroot追読確認：`domain/app_operations.rs:133–144`はSetProject同値時updated:falseを返す。`apps/control.rs:432–463`のconfig result_jsonはoutcome/published/source_revisionで、成功statusも外側effect/cleanupと組合せて確認する。`panes/topology.rs:260–295`はpublication報告を確認後にreplyを組む。no-opupdated:falseを機械的な失敗にせず、journalと最新の希望PJ一致を照合する。

- P22 `crates/sodactl/src/client.rs::http:209–217`を追読し、redirectなし・retry never・10秒timeoutを確認。新CLIの不明結果でHTTP自動再送をしない既存条件を再利用する。PJ操作全体の15秒予算はsetup/個別要求の10秒timeoutとは別に残り時間で切り、期限直前に新しいmutationを始めない仕様が必要。

- P23 `input.rs::route_key:704–729`には既存の多くのoverlayでprefix後のキーをQuit以外消費する共通ガードがある。新file overlayもこの集合へ入れる。global Cycle/MoveTab等はその後の通常キー表にあるため、通常キー表だけを見るとmodalでの切替を誤って許す。新しいキー・画面追加時はこのガードと入力の複数集合を合わせて確認し、分割prefix+Tab等の実/単体回帰を置く。

- P24 architecture新アンカーをroot追読：`protocol/git_diff.rs::CommitDiff::{from_value,encode}`はstatus/patchとversion/workspace/commit_idでpath echoなし。`connection/git.rs::git_commit_diff`は同じenvelopeを検証し、worktree側は`valid_for(mode,path)`も使う。designのpath整合の記述を要求束縛へ補足した。`Viewer`は`signals:Signals`を持つ（tab.rs:245）ため、新機能のTUI実行中状態は既存file_result同様Signalsへ置き、Viewer/Controlsの再生成を越える所有をarchitectureへ明記した。`soda/launch.rs:280`の通常入口とsoda.rs::report_terminal_exitもrootが照合済み。

- P25 tasks準備時のroot再照合：`runtime/apps/catalog.rs::Broker::catalog` はepoch/workspace_id/source_revision/candidates/instancesを返し、`catalog_bytes`で有限化する。`runtime/apps/journal.rs::Record::value` はconfig/call domain、queued/running/succeeded/rejected/uncertainとeffect/delivery、cleanup/error/result_json/author_errorを出す。`runtime/http/apps.rs`はcatalog/operation要求1024 bytes、changeはCONFIG_BYTES、catalog/operationは200・changeは202、各処理で同sessionのlive ConnectionGrantを再確認する。`control.rs::complete` の成功内側revisionとcatalog revisionをD9の保守的な採用fenceに再利用でき、新wireを要しない。新CLI workspace.rsは未作成、既存main::main専用早期dispatchとclient::server/http/response_bytesを起点とする。

- P26 T1実装時root追読：`runtime/http.rs::{fixed_http_error_code,failure,operation_error}`は厳密なerror/codeのみのJSON。Busy→429/rate_limit、Conflict→409/invalid_request、InvalidInput→400/invalid_request、NotFound→404/not_found、Unauthorized→401/authentication_required、ObservationLimit→413/input_limit、その他503/unavailable。未知status/codeや壊れたerror bodyを送出後の確定拒否と誤認しない。`panes/hub.rs::execute(Operation::App)`はselect→apply_change_report.await→job.completeを同じHub操作内で実行し、成功publicationと記録のsource_revisionを確認してから次の操作へ進む。

- P27 T2準備のroot追読：`runtime/http/files.rs::{error_parts,body_limit}`は401/authentication_required、404/file_not_found、400/file_invalid、409/file_stale|file_changed|file_unsupported、429/file_busy、504/file_timeout、503/file_cancelled|file_io|file_internal。saveのみLARGE_BYTES、他通常files要求SMALL_BYTES。通常workspace汎用error/codeと異なるため、新CLIの有限response分類はfile/Gitの既知コードも扱い、未知/壊れた送出後返信はunknownへする必要がある。通常cookieで認証し、files APIに管理WSのgrantは要らない。

- P28 `runtime/http/files/git.rs::git_error`のroot追読：409/git_path_not_file|git_unsupported|git_changed、413/git_limit、503/git_cancelled|git_failed|git_unavailable。GitFailure::Scopeは通常file error_partsへ委ねる。これらの有限コードが通常Gitの名前付き拒否で、未知文字列をそのまま診断へ返さない。

- P29 PJcontrollerのroot静的照合：`runtime/apps/journal.rs::Record::expire`はexecuting_config時にstatus=uncertain/effect=unknownへ進めるがcompletion/terminal_atを付けず、実IOが終わって`AppJob::complete`→Record::finishが来るとsucceeded/rejected等へ更新する。従ってuncertainを不変の終端や新変更可の根拠にしてはいけない。元IDの観測を保持し、送出を再試行せず後続settlementを受理する必要がある。
