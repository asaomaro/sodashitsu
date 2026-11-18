# 構造設計: machine/current realm/channel

## アーキテクチャ概要
設計のnative schema/36byte header/予算と全15ACを継承する。一般sessionとOS認証bridgeを混同せず、local Aが選んだactual Bだけにcurrent要求を送る。

```mermaid
flowchart LR
 Account[A actual Cookie / machine owner] --> Scope[immutable scope lease / current registry]
 Scope --> Proxy[A authenticated HTTP WS proxy]
 Proxy --> Mux[A finite mux / physical link pin]
 Mux --> SSH[owned OpenSSH child / fixed soda bridge]
 SSH --> CLI[B bridge CLI / private endpoint / peer UID]
 CLI --> Peer[B actual Unix peer / server instance]
 Peer --> Realm[B ephemeral role realm / domain Secret]
 Realm --> Service[B actual Shared / HTTP WS / Hub / brokers]
 Registry[A catalog IO / known operation] --> Scope
 Meta[B bounded Source summary] --> Mux
```

矢印は要求/byte/有限metadataであり、Cookie転送やUIへのcredential付与ではない。remoteのPTYはB Hubが所有し、Aの接続終了はPTY停止とは別。

## コンポーネント / 依存
- `crates/machines/src/{profile,registry,operations,limits}.rs`（新）: strict native DTO/UUID/SSH target/remote directory/版・件数・bytes、純粋intent/record遷移。OSやauthを偽実装しない。new id/entropyはhost側から与える。
- 同`{wire,control,flow}.rs`（新）: bounded incremental header/control codec、global seq/UUID/role/credit/half-close/closing状態。dataは任意bytes、controlはstrict JSON。型に秘密のDebug/Serializeを付けず、ResumeTokenだけの明示wire encodeを使う。
- `auth/{secret,crypto,model,state,worker}.rs`: normal Secretのrepresentation/保存hashを維持し、Bridge tag/domainとruntime-only bounded ephemeral entriesを追加。private auth factoryがactual Unix proofから発行/失効し、一般Cookie parse/buildとAuthDataはBridgeを受けない。
- `runtime/bridge/{endpoint,peer,realm,dispatch,summary}.rs`（新）: StateFiles checked root/endpoint atomic IO、safe Unix listener/actual UID、ephemeral realm/role/期限/再接続、private Shared view、Bサービスとsummary。wireのowner/UIDを根拠にgrantを作らない。
- `runtime/machines/{mod,catalog,operations,link,mux,scope,proxy}.rs`（新）: Aのsingle catalog writer/known ID、SSH childとreader/writer/reaper、実physical link、logical scope/current registry、local auth付きproxy。Hub/Source guardを保持してSSH/IOをawaitしない。
- `runtime/{mod,storage,transport,http,ws,lifecycle}.rs`: mandatory machine/bridge handles、actual resource budget共有、一般session/bridge actorの分離、shutdown/drain。bad remoteをglobal faultにせずlocal/別machineを保つ。
- `crates/server/src/bin/soda.rs`: Action::Bridgeを追加。fixed command、bounded Connect→private Attach、protocol stdout/固定stderr、real IO終了。bridgeはcurrent-thread runtime/有限stdio workerを使い、軽いrelayにCPU数分のworkerを作らない。serveの通常動作を維持。
- `crates/sodactl/src/machines*.rs`（新）とparse/client: local管理/known refと最小machine state/pane read。root URL/sessionはAであり、B credentialを持たない。
- `web/src/{machine-model,machine-client,machine-scope}.ts`（新）、`components/{MachineManager,MachinePicker,WorkspaceSession}.vue`（新）、App/client: root account/metadataとworkspace clientを分離。actual scope/phase/generation/退出確認/keyboard/focusを所有。remoteで未対応のApp/display/write providerを出さない。
- private SSH fixture、二server/realPTY/served browser、permanent smoke/source inventory/台帳。Paramikoはtest toolだけで、製品はRust＋system OpenSSH。

## インターフェース / current authority
### OSからの根拠
`OwnedEndpoint`はStateFilesの実private root identityとboot UUIDから作る。`VerifiedUnixPeer`はaccepted/connectしたUnixStreamのkernel UID、checked root owner、instance handshakeが一致した場合だけ作る非Deserialize内部型。B `RealmFactory::open(peer, role)`はこのproofとactual AuthService/ClientsからのみBridge credentialを発行する。AやBの一般HTTP requestにproof/bridge_actor fieldを設けない。

`Secret`はNormal/Bridgeの内部domainを持つ。`from_bytes/parse/CookieName`はNormalだけ。verifierはNormalについて既存のSHA256(text)を維持し、Bridgeだけprefix/tagを含む別domainとする。normal parseした同じraw textではBridge map/ownerへ到達しない。Bridge credentialはAuthDataへ書かず、verify_session/session_owner_currentはactual loaded/blocked/generation/realm lifetimeを検査する。

`BridgeActor`はrealm/role/失効watch/実Bridge Secretを持つ。Bは同じauth/Clients/StateFiles/Hub/brokersを参照するprivate `Shared` viewを作る。session helperはこのviewならactor.current()からsecretを取り、一般TCP viewではCookieだけをparseする。brokerのCallerGrantは同じactual AuthService/Clientsで照合し、WSは通常のClientLease/ConnectionGrantを生成する。一般Cookieやframe booleanをその代用にしない。

Bridge private routerのouter layerでrole/path/method/ヘッダー構造を検証する。known internal Hostへ正規化して既存admissionに入れ、Cookie/Origin/Authorization等はforwarded権限として扱わない。login/logout/token/再machine/非対応providerを閉じる。private bodyやheaderを読むことでShared.actorを生成しない。

### Aの所有型
- `CatalogSnapshot`: persisted revision/profilesとruntime boot UUID。record/dedupは別memory、Root auth owner/runtime/operation idに固定する。
- `ProfileEpoch`: id/target/remote_state_dir/enabledに対応するgeneration。label-only変更では保持。target/disable/removeで旧currentを失効する。
- `PhysicalLink`: 1回のSSH child、Connect nonce、read/write sequence、実終了watch/JoinSetと全channel資源。callerがdropしてもreaperまで所有する。
- `RemoteRealm`: B instance/realm/resume token/roleとA actual owner/ProfileEpochへの対応。一般A CookieやB auth Secretをwireへ入れない。
- `ScopeLease`: A boot/actual auth owner/ProfileEpoch/B instance/realmの論理UUID。現在physical bindingは別pinで、各jobが受理時に取得する。
- `ProxyJob`: exact ScopeLease/physical pin/operation分類/bytes-started/timeout/cancelとactual completion。旧jobを新physical linkへ移さない。

同B instance/realmへの検証済resume時だけ、ScopeLeaseのcurrent physical bindingをatomicに差し替えられる。old pin/jobは失効・結果不明のままで再送しない。新peer instance/新targetは別ScopeLeaseで、old resume capabilityを送らない。

## strict wire（design値の具体化）
全frameはdesignの36byte header、non-nil UUID、方向global seq、reserved zeroとpayload boundsを持つ。link controlのUUIDはAが生成したConnect nonce、stream control/dataは実channel UUID。controlではunknown/duplicate field、nil/noncanonical UUID、role/enum/上限外を拒否する。

| kind | number | payload exact shape / 用途 |
|---|---|---|
| Connect | 1 | `{version:1,state_dir}`（8KiB）。A→SSH stdinの最初、seq1 |
| Attach | 2 | `{version:1,expected_instance_id}`。CLIがprivate endpoint/peer検証後にConnectと同header/seq1でB Unixへ送る |
| Hello | 3 | `{version:1,api_version:1,server_instance_id,capabilities}`。B→A seq1、header nonce一致。CLIもexpected instance一致を確認 |
| RealmOpen | 4 | `{request_id,role}`。role summary/terminal-client、actual linkのpeerからだけ |
| RealmReady | 5 | `{request_id,role,realm_id,resume_token,remaining_ms}`。秘密は内部SSHだけ、24h以下 |
| RealmResume | 6 | `{request_id,realm_id,resume_token}`。同instance/offline/grace内のみ |
| RealmClose | 7 | `{request_id,realm_id}`。actual owning linkに所属するrealmのadmissionを失効 |
| RealmClosed | 8 | `{request_id,realm_id}`。admission閉鎖のackで、remote job取消/PTY停止の証拠ではない |
| Open | 9 | `{request_id,realm_id,kind}`。kind http/ws/summary、headerがnew channel UUID |
| Opened | 10 | `{request_id,credit:65536}`。role/currentと64-slot budget受理後 |
| Data | 11 | nonempty raw bytes、最大16KiB |
| Window | 12 | cumulative consumed u64BEの8bytes。strict増加/既送信量以下/credit上限を検査 |
| HalfClose | 13 | empty。送信側のData終端、受信方向は残す |
| Close | 14 | `{reason}` fixed enum。新dataを止め、unsent dataを破棄してclose intent |
| Closed | 15 | empty。既送信dataより後にack、双方の実stream終了へ進む |
| Ping/Pong | 16/17 | `{id}` UUID。pongは現在pending idだけを受ける |
| Error | 18 | `{request_id,code}` fixed enum invalid/unsupported/busy/changed/unavailable/closed/expired/unauthorized |
| Goaway | 19 | `{reason}` fixed enum。linkを終了しrealmを閉鎖/切断処理する |

ConnectはCLIだけ、AttachはB Unixだけが受ける。CLIはConnectをboundedに検証し、private state root/endpointを調べてsafe connect＋server UIDを検証する。Bはactual client UIDを照合後Attachのinstanceを確認しHelloを返す。CLIはそれ以後をbounded byte relayする。各方向seq1のbootstrapを置換するのでAの次frameはseq2で、CLIが独自にseqを増やさない。

capabilitiesはcanonical順/重複無しの`workspace-v1,terminal-v1,files-read-v1,work-read-v1,agent-observe-v1`。base2件必須、未知api/version/capabilityは握り潰さない。operator/reverse/renderer等を告知しない。

RealmResumeの成功responseもRealmReadyを使い、request_id/role/realm_idを既存realmへ相関する。Close/Goawayのreasonはclosed/cancelled/expired/changed/invalid/unavailableに限定する。

全controlのrequest_idはUUID。pending control全体32、5秒。responseはid/role/現在phaseへ相関し、未確定要求の別ID再送でrealmを増やさない。Open/Realm response送信不能時も実資源をownerが回収する。

## flow / actual completion
Core flowはchannel phase Opening→Open→HalfClosed/Closing→Closed、credit/sent/consumedとseqを保持する。Windowは既送信累計以下でstrict増加、creditは最大64KiB。返却するcreditはactual downstream readした分だけで、frameを受けただけで返さない。各方向lazy queueは64KiB/channel、1link16channel＝2MiB両方向＋control512KiB以内。

writerはcontrol優先かつchannelごと1data chunkのfair round、complete frameだけを直列writeする。Closing時はunsent dataをpurgeし、既に物理writeしたframeより後にClosedを送る。ackが先に旧dataを追い越さない。closing entryはack/実stream終結まで保持し、UUID/slotを返さない。HalfCloseはread response方向を落とさない。outstanding UUID/queueは有限、unknown channel/seqの仕事を作らない。

pipe/socketのwriteが停止すれば有限deadlineでそのlinkを閉じ、actual SSH child/stdio/read/write/virtual jobsをjoinする。ActorのMutex/Source guard内でwrite/awaitしない。B virtual HTTP/WSはexisting transport64 slotsを共有する。caller futureをdropした時点でslot/child/StateFiles leaseを回収済みとしない。

## realmと再接続
B realm tableはglobal64/perlink16、role/peer UID/instance/secret/owning link/absolute24h/grace deadlineを持つ。resume tokenはprivate memoryの256bit、constant-time比較、通常Cookieではない。attach中の二重resumeはbusy。detachedから同UID/同instance/同realm/token/grace内だけresumeし、ACK喪失でも別realmや別tokenへ作り直さない。新linkのcurrent bindingが確定するまでA proxyを再開しない。

B link EOFは全inner streamを閉じ、realmsを60秒graceへ移す。入力ConnectionGrantは旧WS lease終了で失効する。受理済みbroker IOはBが保持し、同realmのverified resume後は既知receipt ownerとして再観測できる。grace/absolute期限/reset/fault/shutdown/explicit closeではBridge authを失効し、Clients revocationをguard外で通知する。normal AuthDataへのtouch/saveはしない。

A logoutは当該local ownerのscope/realmだけを閉じる。globalなenabled profile/SSH intentは別であり他のlocal利用者の接続とremoteのPTYを勝手に止めない。disable/remove/target変更/manager stopは該当profileの全scopeを失効し、可能ならRealmClose、capability破棄、physical childを実回収する。A restartは新bootでresume memory無し、B restartは新instanceで旧能力を受理しない。操作・入力を繋ぎ直しのために再送しない。

## catalogの不可逆境界
operation keyは(actual local owner,runtime_id,operation_id)、persistent catalogとは別。single writerがexpected revision/ProfileEpochを検査し、probeとsaveはguard外のowned job。保存直前までcaller/取消/期限/currentを再確認する。

atomic replaceが既知Replacedなら、caller取消/logoutが後から来てもその保存済みcatalogをsystem currentへ反映する（現在のcallerを偽って別saveをせず、実effectを隠さない）。これは受理済み設定の公開であり、stale userへ新しいinput grantを渡すことではない。noneなら旧catalog、unknown/unsafe cleanupならmachine admissionを止めstatus unknown。known stored bytesを無視して旧権限を動かし続けない。

enable/add/replaceのprobe linkはowning jobが持ち、known publish後に同じ実linkをmanagerへ移せる。失敗/取消前commit無しなら実close/join。label-onlyはProfileEpoch/SSHを変更しない。record照会はowner/runtimeが不一致なら実行済み/未実行を作らず、oldbootはmachine_changedとしてcatalog再読を求める。

## summary / proxy / consumerの境界
summary roleのstate_readはB Sourceからのbounded派生metadataだけを意味する。summary channelはinitial/実Source変更でstrict `{version:1,workspaces:[{workspace_id,label,label_truncated,tab_count,pane_count}],truncated}`をlength-prefixで送る。最大64workspace、labelは256 UTF8 bytesで境界切詰めを明示、32KiB。全文Domain/PTY/history/LLM状態を複製せず、Aは4 active分128KiBを保持する。受信例外/超過で当該linkだけを閉じる。

`GET machines`はcatalog＋status（128KiB）、summaryの全量を混ぜない。machines subscriberへcatalogと各summaryを別packetで送り、初期分もone pending packet/watch coalesceでboundedにし、全snapshotをclient数分のunbounded queueへcopyしない。未購読時summary streamを閉じ、enabled SSHのkeepaliveだけを残せる。

A proxyはactual CallerGrant/ScopeLeaseとphysical pinを照合し、Bへはprivate actor付きHTTP/WSをMuxStream上で接続する。local Cookie/Authorization/Origin/Hostを転送しない。Bの実connection UUIDがSoda-Connection-Idとして来ても、B自身が同Bridge realm secret/WS lease/pane/runで検査する。Aのlocal input grantへ読み替えない。

機能allowlistとbody/header/status/unknown分類はdesignを正典とする。http channelはone request/response（keepalive/pipeline無し）、ws channelはnative soda.v1 upgradeだけ、summaryは上のmetadataだけ。private HTTP role guardの後にknown internal Hostを使い、existing admission/サービス処理を再利用する。後続のarbitrary HTTP URL/recursive machine/credential/renderer bridgeを生やさない。

WorkspaceSessionはscopeごとにimmutable Client.Environmentとowner群を作る。same peer/realm resumeはClient epoch/connectionを更新し、component keyをphysical SSH IDで変えない。new peer instance/targetでは旧viewを入力停止して退出確認を通し、dirty/known unknownを消して自動new viewへ移らない。管理/selector/metadataはroot account側、workspace/PTY/readonly toolsは選んだscope側。未対応app/display/writeはownerとview双方で閉じる。

## 予算 / 検証 / 分割
数値予算はdesignの単一正典。source facts/一次実験はresearchを参照する。OS boundaryはactual kernel credentialを使用し、sameUID positiveだけで別UID拒否済みとしない。mismatchの実Unix経路/guard陰性と、実第二UID processの有無を区別して記録する。

候補subtaskは01-core（DTO/registry/wire/flow）、02-bridge（B endpoint/auth/realm/CLI）、03-ssh（A catalog/manager/owned SSH/mux）、04-proxy（A auth/current HTTP/WS/summary/最小CLI）、05-ui（scope固定/管理/選択/served DOM）。共有fileはproducer順に直列、子はtasks→coding→test→review、親は全結線test/review/local deliver。各重要taskを独立taskcheck、全子/親cross/fresh final、修正再点検、各task local commit/途中push無し。

全15ACのcaller/現物入力とroot/remoteの割れ目は親tasksで担当を固定する。各子だけの合格を全体の合格にしない。private real OpenSSH→Rust bridge→B actual serverとA served Vue/CLI、same UUID/SSH切断/slow/peer restart/logout/known receipt/PTY非停止、JS/CSS一致とcommitted外部targetを親で検証する。上位T7/T8/T9/T10/T13/T11/T12と未対応remote consumerは台帳に残して継続する。
