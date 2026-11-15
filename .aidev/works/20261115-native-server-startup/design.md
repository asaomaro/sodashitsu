# 仕様: native server startup（Linux loopback）

## 方針 / 実物の根拠
research A1–A9がroot確認済みの現行producer/consumerと一次source。native AuthService/SessionDocument/persistを直接結線し、旧285method/保存形式を再現しない。まず同一PCのread-only server/CLIを起動し、TLS/LANは親T4の次sliceまでbind拒否。live PTY/Vueは続く親T5/T6。

## 実装構造 / 依存
serverのnew runtime featureをdefault有効にしauth/serde/tokio/persistIO/domain/axum0.8.9/hyper1.12/hyper-util0.1.21を含め、bin sodaを追加。axum default=false/http1,tokio,ws,json、hyper server,http1、hyper-util tokio,service、Tokio1.54.1にnet/io-util/signal/rt-multi-threadを追加。HTTP2/TLS/圧縮を今leafで有効にしない。Linux以外はruntime開始をUnsupportedとして拒否し、既存libraryのcompileを保つ。

sodactlはreqwest0.13.5 default=false/jsonとTokio/domainを直接利用するnew client.rsを追加。existing debug frame/lineは維持。WS検証はaxumが実際に使うtokio-tungstenite0.29をdevでexact pinする。prototypeでMSRV/feature/実通信を確認済み。product Cargo.lockの既存versionを必要なく更新しない。

## CLI / 利用者の操作
- soda serve --state-dir ABS [--listen IP:PORT]。state-dir必須、listen既定127.0.0.1:0。port0可、非loopback IP拒否、未知/重複flagは入力エラー。引数なしのTUIはまだ未実装とusageを出す。
- readyはstdoutのJSON1行（event=ready/api_version=1/url）。初回tokenはstate保存/初期化/ bind成功後にだけstderrへ明示のtoken_created出力。通常再起動で再表示/再生成しない。Debugや通常エラーへcredentialを入れない。
- soda token reset --state-dir ABSはofflineの明示credential更新。同じprocess leaseを取得しcurrent authを読み、ResetToken/保存/Shutdown成功後に新tokenをstdoutへ1回出す。稼働serverが所有中なら拒否、domainを変更しない。未知/不正authを救済しない。
- sodactl login|session|state|logout --url http://LOOPBACK:PORT。URLは必須、userinfo/query/fragment/非root path/非HTTP/非loopback/port0を拒否。loginだけSODA_TOKEN、他はSODA_SESSIONを使い、secretをargvへ要求しない。loginはSet-Cookieから得たopaque current session secretをstdoutへ明示1行、state/session/logoutはJSON。clientはproxy/redirect/retryを無効化し、総期限10秒/response4MiB+8KiBをchunk追加前に確認。stateはSessionDocument::parseでcurrent検証して出力する。invalid env/入力は2、認証拒否3、通信/保存失敗1、成功0。debugの既存終了コードは変えない。

## Private state / 通常起動と停止
state-dirはprivate0700/currentUIDのdirectory、auth.json/session.jsonは0600相当（group/other権限なし）の通常file。leaf symlink/不正owner/mode/過大/不正JSON/未知schemaを拒否し、chmodや空stateへの修復をしない。新規missingだけ通常初期化。stateのcanonical pathとparent device/inodeを保持し、各IOで再検査する。

server.lockは通常file/owner/mode/nlink/NOFOLLOW/NONBLOCK/CLOEXECを検査し、nix Flock<File>のexclusive/nonblocking lockを全process寿命で保持。lockをunlinkせず、pid/時刻/旧形を読まない。crash後はOSのflock解除で再取得できる。有限operationのLockLeaseは流用しない。協調server間の単一所有であり、同UID/rootの非協調writerを封じ込めるOS sandboxではない。

StorageはArc<ServerLease>/OperationPool(limit2)を持つ。worker closure自体もleaseをcloneして保持する。初期readはauth/domain両方を検証してからmissing domainをSessionDocument::empty(now)で保存。既存current UUID/stateは変更しない。AuthService Initialize→EnsureTokenの保存を確認し、実listenが成功したときだけreadyへ。bind失敗時にreadyを出さず、token_createdは全準備成功後に出す。

AuthStorageのreadはBoundedFile/typed parse、saveはvalidated auth.to_json→WriterGate→ParentDir検査/PreparedWrite→atomic commit。operationは5秒予算。Finished結果/CommitInProgress.wait/取消monitor.settledを区別し、settlement前に完了として返さない。IO異常/不明結果/cleanup未完了はsticky RuntimeFaultを立て、admissionと接続を閉じる。AuthServiceのmemory stateだけを信じて続行しない。atomic renameはfsync耐久性を保証しない。

SIGINT/SIGTERM/handle drop/faultで新accept/admissionを同期停止→HTTP drain/WS取消→AuthService Shutdown（先行accepted intents/touch）→pool settlement/AuthService.wait_stoppedによるworker joinとlease解放。normal完了は全HTTP/WS/pending upgradeとIO回収を確認した場合だけ。drain上限10秒を超えた場合はShutdownIncomplete/非zeroで、取消/完全保存を主張しない。OSで開始済みのsyscallの停止を保証しない。binaryのruntimeはworker2/blocking最大4、incomplete時もruntime終了待ちを成功と混同しない。

## Current API / 認可
GET /healthはproduct=sodashitsu/api_version=1/readyだけ、機密なし。current namespaceは/api/v1。POST /api/v1/loginはdeny_unknown_fieldsな{token:string}でcurrent Secretを検証、AuthService Login完了後だけ200 authenticated:true/Set-Cookie。POST /api/v1/logoutはempty body、cookieのsessionをLogoutし、完了後authenticated:false/clear cookie。失敗は固定error codeを返し、保存成功としない。GET /api/v1/sessionは認証済みならauthenticated:true、GET /api/v1/stateはcurrent SessionDocument。未知path404/method405、上限413/認証401/Host-Origin403/起動停止503/入力400/ログインrate429を固定JSONで返す。payload/credentialをエラーへ反射しない。

Hostは実bind authority（IPv6はbracket込み）に一致する単一headerだけ。absolute-form URIがあればauthority/schemeも一致必須。Originがあれば同じhttp originだけ、複数/不正/null/別originを拒否。Originなしはnative clientの通常要求として認めるがcookie認証を省略しない。queryによるcredentialや旧Cookie/API aliasなし。Cookie header複数を拒否し、CookieName.parseのcurrent canonical Secret/重複拒否を利用。Set-Cookieは既存HttpOnly/SameSite=Strict、TLSなしloopbackではSecure=false。LANは別TLS slice。

GET /api/v1/wsはcookie/Host/Origin/closingをupgrade前に検査しsubprotocol soda.v1を要求。requestはdeny_unknown_fieldsな{id:u32,method:"state_read"}のJSON textだけ。responseは{id,result:SessionDocument}、不正は固定error/必要ならclose、binary入力を操作にしない。domainへ通常Serializeを追加してtyped serdeで表現し、旧raw JSON adapterを使わない。requestごとにcurrent authとclient leaseを再検査し、logout/失効/停止は同期RevocationSink→watch取消へ伝える。既にOSへ受理された送信bytesを撤回する保証ではない。

## 有限transport / 所有
- TCP全体64枠。private safe IO wrapperにOwnedSemaphorePermitを入れ、HTTP→WS upgrade後もsocketが枠を保持。accept tasksはJoinSetで回収する。
- HTTP接続全体20秒（response reader停止も含む）、HTTP1はheader16KiB/64件/buffer32KiB/読み5秒。body8KiB/handler10秒。hyper keep_alive=trueを用い、ordinary responseだけConnection: close、101には追加しない（research probeでfalseがWSを壊すと確認）。通常HTTPにidle keepaliveを残さない。
- pending/active WS合計32枠。Registryがcookie認可と登録を同じ同期区間で行い、logout/closingとの取りこぼしを防ぐ。AuthServiceはstate mutexを解放してRevocationSinkを呼ぶので、registry→verifyの順を使い逆順を作らない。
- WS入力message/frame各1KiB/readbuffer4KiB/writebuffer0/最大write4MiB+8KiB、send3秒/idle60秒。requestごとに1応答、unbounded queueなし。受信frame/message再結合上限はlib設定でも制限する。loginはglobal8件/秒（固定有界window）、WS queryはconnection20件/秒。数値はnative current予算であり旧rate再現ではない。
- RegistryのClientLeaseはon_upgradeへ渡す前から存在し、queued/failed/cold callback/dropも回収。watch senderは同期close/失効を所有、client guardのDropで登録と枠を返す。RootState/Storageはacyclic Arc構造で、accepted workerはprocess leaseを失わない。
- middleware timeout/caller切断でAuthService intentを取消し済みと扱わない。accepted writeはactor/workerの所有で完了し、失敗/不明ならfaultで閉じる。定期PersistTouchedは5分ごと、shutdown前に停止してactorへ新規intentを積まない。

## 検証 / AC
実processはtemp/loopback port0だけ。HTTP/WS/CLI login/read/logout/current restart/token reset・duplicate server・process crash後lock解除・bad保存bytes非上書き・mode/link/Host/Origin/HTTP limits/WS oversize/失効とclosingを検証。accepted auth/IOはgateで切断/停止を作り、late settlementとprocess lease保持を見る。新規機能は正負を検証し、実装中に直した実不具合にはfix-only負対照を付ける。全体テストの理由ない二重実行なし。

- AC1: release soda/CLIと実HTTP/WS/ready/loopback制約。
- AC2: current typed IO/private mode/単一所有/UUID/通常再起動/非上書き。
- AC3: login/logout/offline credential更新/Host-Origin/cookie/WS失効/limitsの正負。
- AC4: callback/actor/IO/接続の所有・停止とsettlement/不明結果。
- AC5: allconsumer/static/適切な負対照/production外部smoke/重要taskcheck/cross/fresh final/task別local commit/docs。親T4のTLS未完了とPTY/Vue後続を明記。

## 分割 / 次工程
複数責務/非同期所有を跨ぐためarchitectureを次に実施。state/actor接続、transport/lifecycle、CLI/binary、統合smoke/docsを概ね30file以内へ分ける。型producer→consumerを同時に更新し、一時の旧bridgeや仮成功Noop保存で起動したと扱わない。
