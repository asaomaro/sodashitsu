# 仕様: サーバ拡張ランタイム

## 概要 / 設計方針
既存controllerを専用ownerで製品へ接続する。read-only ext.features/ext.panesだけを提供し、管理APIは通常Cookie/Host/Originの境界を使う。設定・承認・配布・業務サービスを今回追加しない。D2の通り取消可能なhandlerから直接controllerを駆動しない。

## 対象範囲
server/Cargo.toml、runtime/{mod,storage,transport,http}.rs、新規runtime/extensions.rsとtests/extension_runtime.rs、隔離fixture、docs/extensions-host.md等の進捗記録、必要なsmoke入口。30product files未満。

## 依拠する既存の事実
research F1–F9（各シンボル参照）。具体的にはControllerのstart/reload/restart/stop/resources/watch/log、NoServices、SessionSnapshot::validate、Hub::{current,changed}、StateFilesのserver.lock所有、transport::runの終了順、http::admitのbody上限と認証。新しいAPI/ownerは以下の本設計で定義する。

## インターフェース / データ構造
- `Shared.extensions: extensions::Host`。Hostはcontroller、8件mpsc受付、join、startup問題を持つ。workerにはController/Clients/AuthService/StateFilesとHub.changed receiverだけを渡し、Sharedの循環参照を作らない。
- StateFilesのcanonical private directoryを内部getterで取得。同じdirectoryをOptionsのstate_dir/session_root/home_dirへ渡す。ユーザー登録はextensions.json、承認はextension-approvals.json、無効状態はextension-state.json。cwd省略はstate_dir、projectは解決root。base_envはPATH/LANG/LC_ALL/TZのみOS値を保持、HOME=state_dir。server_urlには実際のTLS/portを渡す。
- 初期publish前にdomainを変換: workspace{id,cwd,project_dir:None}、pane value{id,workspaceId,tabId,label,cwd,shell}。UUIDは再生成しない。root推測/承認は既存controller。PTYの状態/runはこの一覧に含めない。
- `GET /api/v1/extensions`: body空。JSON `{ready,problem,extensions:[{key,decision,state,failures,run_id,digest,last_exit}],problems:[{scope,path,message}]}`。last_exitはnullか{run_id,code,signal,at,reason}。decisionはeligible/disabled/pending/denied、stateは既存as_str。登録のargv等を不用意に返さない。
- `POST /api/v1/extensions/log` application/json `{"key":"user:demo"}` → `{key,lines,dropped}`。上限は既存200行×4096bytes。URLのkey展開は行わない。
- `POST /api/v1/extensions/reload` body空 → `{completed:true}`。
- `POST /api/v1/extensions/restart` application/json `{"key":"user:demo"}` → `{completed:true}`。
- keyは非空ASCII640bytes以内で制御文字なし。unknown fields拒否。body8KiBは共通middleware。リストはread-only同期認証、全管理/ログ操作はsecretをqueueへmoveしworkerで再検査。queue満杯429、停止503、認証失効401、対象なし404、不正400、ホストbusy429、その他503。共通middlewareの固定errorコードを使い秘密や入力本文を返さない。

## 振る舞いの詳細
- Host作成時に初期snapshotをpublishし、owner taskがController.startを所有する。API ready=falseは開始処理中、終了後true。start失敗は固定problemとし既存problemsも表示する。管理は初期start後に処理する。
- domain watchをcoalesceし変更時に最新snapshotをpublish。制御ownerが管理処理中は追従が遅れる。read-only連携のeventual性として文書化し、業務副作用認可はこのleafで提供しない。再読込/再起動の直前にも最新domainをpublishする。
- queue受理後はcallerが切断してもownerが処理を完了。未着手要求はshutdown時にClosedで返す。start/reload/restartの各futureはownerで完走し、busy等は明示して自動再実行しない。
- Clients.stop/faultで受付close、queuedを拒否、Controller.stop。初期start/管理処理と停止が競合した時はstop_nowで先に失効させつつ同じfutureを完走させ、その後stop報告を回収する。ownerがパニック/abortされてもguardでstop_nowしfaultへ移し、StateFilesを持つ回収bundleを独立cleanup taskへmoveする。正常時だけguardをdisarmする。
- ownerはStateFiles Arcを保持し、stop報告後もresourcesのchild/io/request/management/poll/writeが収束するまで保持。完全終了が確認できない場合はErr(ShutdownIncomplete)。transportもconnections/Sharedを所有するdrain taskで待つ。共通10秒deadlineはそのjoin待機を打ち切るだけでtask/ownerをabortせず、leaseを保ち実完了を待つ。pane/extensionの失敗時もauth shutdownを省略しない。cleanup失敗の報告を成功にしない。
- 未登録時はchildゼロ、Node探索/起動なし。既存maintenanceの有限pollは維持。正常状態の正式PSS/CPU達成は主張しない。

## ドメイン固有の考慮
AGENTS.mdの新規current専用、実state不変更、UUID、accepted IO所有、OS sandboxではない制約を適用。is_screenはdefault falseのまま。UI追加はなし。

## エラー処理 / 異常系
不正current登録は既存problem/pending等の安全側挙動を公開し、修復上書きしない。hostのsnapshot変換/公開失敗はClients.faultとstop_now。起動時Nodeなし/native起動失敗は対象ごとの状態・last_exitで診断。管理API成功はcontroller処理完了を示し、子の業務成功を意味しない。

## 受け入れ基準との対応
- AC1: 隔離current設定/fixtureプログラムを入力に、実server＋Rust/native試験子とNode試験子でhello/features/panes/resultを検証。
- AC2: 空/不正設定と未承認projectのfixtureを入力に、一覧・問題・起動markerなしを検証。
- AC3: 実HTTPで作成/削除したworkspace/paneを入力にscope一覧/更新を確認し、NoServices機能だけのhelloを検証。
- AC4: login Cookie、欠落/失効Cookie、不正Host/Origin/JSON/oversizeを入力に各HTTPの拒否/成功を検証。
- AC5: current設定の追加/変更/削除とkeyを入力にreload/restartしrun差分とbusy/errorを確認。
- AC6: 受理済みの保留fixture/取消・stopを入力にowner完了・reap・lease保持・不明の報告を検証。
- AC7: 変更差分から必要なRust tests/fmt/clippy、既存server+web smoke、外部committed worktree検証とfresh reviewを行う。全体テストの不要な二重実行はしない。
