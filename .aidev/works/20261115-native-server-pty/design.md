# 仕様: native workspace/PTY server操作

## 概要 / 設計方針
current domainに一つのbounded mutation ownerを設け、各paneに新規PTY/LiveSession ownerを置く。HTTP callerとは独立したaccepted仕事が保存/起動/停止を所有する。既存state readとWS StateReadを動的documentへ直接切り替え、旧reader/bridgeを作らない。本leafは実shell操作を使える状態にし、継続WS配信/sequence/Vueは次slice。

## 依拠する既存の事実
research F1–F9（runtime Shared/http/ws/transport、StateFiles work/writer/settle、domain model/SessionDocument、auth/Clients、PTY/LiveSession/有限projection）。隔離blocking-start probeでTokio context/Send/result/output/complete exit確認済み。現在のPane.shell/cwdとschema1で実装可能、argv解釈やschema救済不要。

## 対象範囲
server runtime new domain/panes owner・HTTP/WS/停止・StateFiles currentdomain save、既存pty/terminal依存、current domain整合テスト、実HTTP/TLS/PTY試験とproduction smoke/docs。通常2taskで約20file以内。PTY/kernelを再実装せず既存APIを結線する。

## 公開API / データ
すべて既存Cookie認証/Host-Origin/TLS/Cache-Control/noquery/boundedHTTPを共通適用。UUIDは完全なcanonical UUIDを使用（nil拒否）、未知JSONfield/型を拒否。操作中のcaller切断はaccepted jobを破棄しない。

| 操作 | 入力 | 正常結果 |
|---|---|---|
| POST /api/v1/workspaces | {cwd:string,shell:string} strict | 201 {workspace_id,tab_id,pane_id} |
| DELETE /api/v1/workspaces/{id} | 空body | 200 {removed:true} |
| GET /api/v1/panes/{id} | 空body | 200 PaneInfo |
| POST /api/v1/panes/{id}/start | 空body | 200 {started:true} |
| POST /api/v1/panes/{id}/stop | 空body | 200 {stopped:true,exit:ExitInfo} |
| POST /api/v1/panes/{id}/input | application/octet-stream、1..8192bytes | 202 {accepted_bytes:N} |
| POST /api/v1/panes/{id}/resize | {cols:u16,rows:u16,pixel_width:u16,pixel_height:u16} strict | 200 {resized:true} |

createは新規workspace/tab/pane UUID、Workspace::single、focusへ整合した新documentを作る。shell/cwdはabsolute/4KiB以下/NUL無し、shellはprogram pathのみで文字列をshell評価せずargs空。current domain schema1とUUIDを維持する。保存から起動するpaneはconfigured/not_runningで、明示startで同じpane IDの新規processを起こす。createは新規PTYを起動して保存成功後に公開する。

PaneInfoは{pane_id,run_id,status,pid,exit,terminal}。run_idは起動ごとに新規UUID、statusはnot_running/running/stopping/exited/failed。pidは現在の実processだけ、exitはcode/signal/leader_reaped/io_drained/timed_out/group_signal_errorのtyped結果（保存domainへOS PIDを持ち込まない）。terminalは現在のvisible text snapshot: {cols,rows,cursor:[x,y],screen:[string],alternate,bracketed_paste,application_cursor,title}。行はcell.text/widthから構築しwide spacerを二重表示しない。これはplain text閲覧用、色/全bufferを復元するstream snapshotとは区別し次sliceで定義する。nativeflagsをwireへ出さない。screen合計512KiB/応答JSON2MiB上限、不足時は413でpane自体を壊さない。

## 所有 / 行動
1 Hub::start(document,files,auth,clients)でread snapshotのArc<RwLock<Arc<SessionDocument>>>と32intent queue、bounded supervisorを構築。workerはhandler/ServerSharedそのものをcaptureせずfiles/auth/clients/stateだけを保持しcycleを作らない。ready以前に整合を検査、既存current docは修復しない。
2 admissionはglobalRunning/currentSecret/queue枠を同期検証。jobにSecretとpayload/oneshotを所有させ、worker側でcurrentSecretを再検証して未着手失効仕事はUnauthorizedと明示（無effect）。すでに開始した保存/起動は完了/失敗へsettleしcaller dropだけで中断しない。logoutで接続が閉じてもworkspace PTYは通常保存対象として残る。admission後のglobalstopはqueueをcloseしaccepted仕事を順にsettle、最後に全PTYを止める。
3 create: UUID/typedcandidate→有限spawn-start permit2を取得しblocking callbackでPty::spawn→child/supervisor/独立ExitObserverを所有→StateFiles.save_domain(expected,new)→snapshot/pane slot公開→201。保存失敗は所有childをstop/drain/observeしてglobalfault。spawn失敗はcandidateを保存しない。blocking callbackはfiles leaseとpermitをcapture、caller/manager timeoutでOS開始仕事を放棄しない。
4 save_domainはStateFilesのwriterをasync直列gateへ置換してpool2/5sを共有する。owned mutex guardをblocking callbackへcaptureし、待機caller取消でも開始仕事の排他を早期解放しない。元のWriterGateはfail-fastであるためauth/domainの通常競合をglobalfaultにしないようruntimeだけで置換する。current typed documentがexpectedと一致することを読み直し、違う/不正/missingは非上書きでfault。通常atomic replace、outcome/settlement完了後だけpublicsnapshotを更新。Auth保存との同時writerを防ぐ。powerloss fsync保証は追加しない。
5 pane ownerはPty+LiveSession（Owner）と32control queue、stopwatch、独立ExitObserverを所有。read→feed→有限pendingquery→try_writeを行い、idleでも150ms同期期限をdrive。pendingqueryとfresh応答の合計64KiB/1024、Full時はretainして期限2s付きretry、超過/Poisoned/IO失敗はpane failedとして子を止める。input Fullは429/accepted_bytesを返さず未受理、202はPTY queue受理の意味でchildが読んだ保証ではない。入力/resize/terminal snapshotは同ownerで順序を保つ。
6 resizeはPTYとterminal両方を事前validate、既存nativegeometry/grid/cell予算を維持。pixel両0ならunknown、両正で整数cellサイズが得られる場合だけCellPixelsを更新。片方0/寸法不足は400。実syscall後の片方失敗はpane failed/停止として不整合成功を返さない。
7 stopはqueue外watchで要求、ownerは残readをdrainしExitReportを確認、完全条件を満たして200。再startは前owner join/observer complete後だけ。deleteは対象workspace全paneへ先にstopを配り、全join/observerを確認してからcandidateを保存しpublicから除去。stop失敗/unknownなら削除成功にしない。
8 global stop: HTTP/WS admissionを閉じる→Hub acceptedqueueをsettle→全pane同時stop→owner join+独立ExitObserver/IO終了→auth Shutdown/join→IOpool/lease。managerの既存10s drainを維持、超過/未回収はShutdownIncomplete。cold/panic drop guardは子停止を要求し、Hubは別に持つExitObserverで回収を確認、join errorをcomplete成功へ変えない。

## 資源 / 例外
workspace/pane slot最大64（現leafは1workspace1pane、保存済複数tab/paneも総数64以内）。動的read snapshot4MiB、HTTP上限/認証/接続数は既存。queue32job、input8192、PTY chunk8192/inputqueue32/outputqueue32、spawn2、LiveSession既定132x43/history5000/cells2M、native上限を維持。snapshot/control jobはqueue枠内で有界。Runtimeに新しいunsafe/Node依存なし。

不正入力400、認証401、HostOrigin403、未知UUID404、既存running/start重複や停止状態409、容量/queue429、snapshot413、初期spawn失敗/保存/未知結果503。errorは固定categoryでprogram/cwd/input/secretを反射しない。失効や容量不足で新しい状態を救済/移行しない。失敗後に残るconfigured pane/終了履歴と実runningを区別する。

## ドメイン固有の考慮
current UUIDと参照整合を保ち、削除workspaceがfocusなら残存対象へfocusを更新またはNone。新規shellはAPIで明示されたprogram、保存からの再起動はuserの明示startのみ。Node/既存PTY引継ぎや旧形式readerは無い。read-only CLIとWS state_readはdynamiccurrent型をそのまま読む。正式性能/OS/stream/Vueは親後続。

## 受け入れ基準との対応
- AC1: owned temp cwd/実fixture program/独立stateとHTTP/TLS cookieを入力にcreate→input/read/resize→stop/start→delete、CLI/WS動的stateを確認。
- AC2: 手製Unicode/VT/query/idle sync fixture、invalid UUID/shape/cookie/Origin/chunk/geometry/queueを入力に正負と再読取りを検証。
- AC3: current state bytesとUUID/config、通常stop/restart/explicitstart、悪い保存/missingprogram/注入saveerrorを入力に非上書き・失敗/不明非成功を検証。
- AC4: paused accepted save/start、callerabort、Full/childexit/ownerabort/stop/FDと独立ExitObserverを入力に資源/settlement/leaseを検証。
- AC5: current差分にscoped回帰/必要負対照/全consumerstatic/release+committed外部smoke/fresh finalを適用し各task localcommit。親T5はWS配信/sequence/再接続を残し次へ。
