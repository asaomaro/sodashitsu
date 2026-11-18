# 調査: native SSH machine/current channel

## 調査の問い
- Q1: 現Rustの実認証/状態/HTTP/WS/終了/CLIをどこで結線するか。
- Q2: 保存したSSH機能の利用者価値と、再現しない旧wire/保存/定周期は何か。
- Q3: SSH remote commandとprivate実SSH fixture、Unix peer認証は実行可能か。
- Q4: current API/URL/frame/body/actorをmachine scopeへ切り替える際に何が影響するか。
- Q5: native UIの開閉/確認/keyboard/focusの確立パターンは何か。

## 判明した事実
- F1: 現runtimeはLinuxのみ、Configはabsolute state_dir、非TLS listenはloopbackに限定する。SharedはAuthService/Clients/StateFiles/Hubと各service brokerを共有し、machine/bridge moduleを持たない。根拠:`crates/server/src/runtime/mod.rs::Config::validate,Shared,Server::start`。
- F2: StateFilesは0700・owner/identity検証したdirectoryとserver.lockのFlock/O_NOFOLLOW/0600/nlink1を保持し、同じstateを複数serverが所有しない。checked_parent/OperationPoolでaccepted IOを所有し、AuthStorage/Domain保存も同じnamespaceを使う。根拠:`runtime/storage.rs::ServerLease::{acquire,parent},StateFiles::{checked_parent,directory,open}`。
- F3: CallerGrantはactual AuthService/Clients/Secretから作られ、runtime pointer/session statusを再照合する。Clientsはauth verifierごとに接続を登録し、logout/resetで取消を通知する。ConnectionGrantはlive WS leaseと同じsessionに結び付き、remoteのidだけでは入力grantにならない。根拠:`runtime/caller.rs::CallerGrant`、`runtime/lifecycle.rs::{Clients,ClientLease,ConnectionGrant,RevocationSink}`。
- F4: AuthServiceのIssueSessionは既存MAX_SESSIONSで入場しAuthDataへverifierを保存する。verify_session/session_owner_currentはmemoとblocked状態を参照する。bridgeでそのまま使うと一般sessionの保存枠/永続化へ影響するため、OS認証を理由に架空Cookieを渡したりtokenを読んだりする代用はできない。bounded ephemeral/実callerへの結線はdesign事項。根拠:`auth/state.rs::Command,AuthService::{verify_session,session_owner_current}`、`auth/worker.rs::Worker::issue`。
- F5: HTTP admissionはactual Host/Origin、query無し、auth/current/fixed errorとroute別body上限を共有する。HTTPだけのreadonly serviceもあるため、全remote操作へWS入力grantを要求する変更とは区別する。根拠:`runtime/http.rs::{valid_origin,admit,router,session}`、`http/{agents,files,work}.rs`、`web/src/client.ts::agentObserve`。
- F6: HTTP inventoryはstate/session、workspace create/delete/operations、pane info/status/action、apps catalog/change/operation、plugin operations、extensions/change/registration、displays/settings/content、files6操作、work2操作、agents observe、WS、public assets、bearer display-artifacts。WebSocketはstate_read/pane subscribe-unsubscribe-ACK/input、display subscribe/frame/ACKとbounded renderを扱う。WS inputは8192byte/UUID/run/connection fence。根拠:`runtime/http.rs::router`、`http/{agents,files,work}.rs::routes`、`runtime/ws.rs::Method,decode_input,run`。
- F7: transportは64connection/8TLS handshake、5秒header/handshakeと20秒serve drain等の予算を持ち、WSのclient leaseだけでTCP資源の終了を判断せず実permit返却も待つ。machine追加も同じaccepted ownershipを保つ必要がある。根拠:`runtime/transport.rs::{SocketIo,connection,run,wait_transport_resources}`。
- F8: Vue ClientはEnvironmentのfetch/socket/sleepを注入でき、defaultは同origin absolute path/固定WSである。startはsession確認→WS、epochでpending/render/inputを失効し、mutationsを再送しない。Appはconst Clientと複数service ownerを共有するため、URL変数だけ差し替えると旧jobが別machineへ流れる危険がある。根拠:`web/src/client.ts::{Environment,defaultEnvironment,Client::{open,clear,lost,http,input,view}}`、`web/src/App.vue`。
- F9: display iframeはFrameHostがlocal `/display/{mode}.html`を作りnonce/MessagePort/opaque origin/permissionを検査する。artifactは絶対URLではなくtyped token/path `/display-artifacts/<64hex>`を返し、script frame CSPは現在のHost originのartifact prefixだけを許す。machine prefixと匿名bearer/opaque iframeを、一般のCookie proxyへ無差別に通せない。根拠:`web/src/display-frame/host.ts::FrameHost`、`crates/artifacts/src/types.rs::Token::path`、`runtime/artifacts/open.rs::finish`、`runtime/http/artifacts.rs`、`runtime/assets.rs::{script_origin,serve}`。
- F10: 固定参照の保存SSHは、1targetに1SSH child＋複数channelを持ち、同じremote server/PTYの所有はremoteへ残す。原資料のcatalogは64台/64KiB、旧非UUID profile id、poll/backoff、旧native wireであり、これらの値/形をRust受入条件にしない。旧SSH remote commandは固定soda bridge＋検証済sessionだけで、宛先前に--、BatchMode/接続期限を指定する。根拠:固定参照HEAD176b202 `docs/machines.md`、`machine/{MachineCatalog,MachineLink,MachineManager,sshArgs}.ts`（Root read-only）。
- F11: OpenSSHはcommand追加引数を空白で結合してremoteへ送る。local shell=false/argv配列だけではremote shell注入対策を終えたことにならない。BatchModeはpassword/hostkeyの対話を無効にし、-F指定はuser/system configの扱いを明確にする。根拠:公式[ssh(1)](https://man.openbsd.org/ssh.1) DESCRIPTION/-F、[ssh_config(5)](https://man.openbsd.org/ssh_config.5) BatchMode。productionのhostkey確認を無断で弱めない。
- F12: この環境の/usr/bin/sshはOpenSSH9.6p1、sshdは無し、Paramiko4.0.0/cryptographyはtoolとして導入済み。private HOME/cwd/PATH/key/known_hosts/config、real OpenSSH→Paramikoの公開鍵認証とfixed `soda bridge` exec、NUL/非UTF8を含むbinary往復を実行して成功した（ssh-feasibility.log / explorations/ssh_probe.py）。daemon/実ユーザーのSSH/agentは使わない。Paramiko callbackがcommandを受け、stdin/outへ接続するのは公式[server](https://docs.paramiko.org/en/stable/api/server.html)/[Transport](https://docs.paramiko.org/en/stable/api/transport.html)とinstalled sourceでRoot確認。これはSSH fixture実現性だけで、Rust bridge製品受入ではない。
- F13: 現Tokio1.54.1は安全なUnixListener::bind_addr/UnixStream::connect_addrとpeer_cred.uidを提供し、stdのLinux abstract SocketAddrとFrom変換できる。private小Cargo projectでactual abstract bind/connect＋双方のkernel peer UID検査＋IO joinを実compile/runして成功（unix-feasibility.log）。filesystem socket長制限やstate_dirのsocket命名、endpointのprivate保存/identityはdesignへ。根拠:installed `tokio-1.54.1/src/net/unix/{listener,stream,socketaddr,ucred}.rs`各公開関数。新unsafeは不要。
- F14: actual第二OS UIDの起動は現時点で未実行。sudo -nはpassword required、userns内root化は可能だがouter UIDは同じであり別UIDの証明とはしない。UID拒否・private namespace/peer provenanceのformal検証方法をdesign/tasksで明示する（test-only期待owner差替えと実別UIDの結果を区別）。上記positiveだけでOS境界全体を受入済みにしない。

## UI規範との照合
- 公式[APG modal dialog](https://www.w3.org/WAI/ARIA/apg/patterns/dialog-modal/)はmodal内初期focus、Tab/ShiftTab循環、Escape、閉じた後の起点/現存fallbackを定義する。[HTML dialog](https://html.spec.whatwg.org/multipage/interactive-elements.html#the-dialog-element)はshowModal/close/cancelとtop-layer/inertを提供する。機械状態の更新はfocus移動の起点ではない。
- 既存のWorkInspection.vueはnative dialog/heading初期focus/Tab/IME cancel/イベントstop/current opener fallbackを実装。AppManager.vueは変更確認と既知operation ID/unknownの表示を持つ。AgentObservation.vueは期限後も同じtextareaを保持し、古い本文を消してfocusを保つ。Rootがこれらを既存の確立した3例として参照する。新machine管理もnative input/select/button/一つのmodalを優先し、確認取消・接続失敗・別machine選択とfocusの関係をdesignで固定する。根拠:`web/src/components/{WorkInspection,AppManager,AgentObservation}.vue`。

## 影響範囲 / 実装アンカー
- A1: new core `crates/machines`（未作成）/Cargo.toml — current profile/strict codec/finite multiplexの分離候補。旧wire readerを作らない。
- A2: `runtime/storage.rs::{StateFiles,ServerLease,checked_parent}` / `persist/file.rs::{ParentDir,ReadPolicy}` / `persist/atomic.rs` — registry/endpointの実IO/保存/public effect/所有。
- A3: `auth/{state,model,worker}.rs` / `runtime/caller.rs` / `runtime/lifecycle.rs` — OS根拠からactual認証への狭い結線と失効、一般session枠/保存を乱用しない。
- A4: `runtime/{mod,transport,http,ws,tls}.rs` / `runtime/http/*` — real bridge listener/Shared/cleanup/actual HTTP-WS/machine scopeの結線。各serviceのbody/authority/fixederrorを落とさない。
- A5: `crates/server/src/bin/soda.rs::{Action,parse,run}` / `crates/sodactl/src/{main,client,operations}.rs` — fixed remote bridge/stdin-outとnative管理入口。現sodaはserve/token reset/helpのみ、state_dirはexplicit absolute。
- A6: `web/src/client.ts::{Environment,Client}` / `web/src/App.vue` / `components/{PaneView,TerminalPane,WorkInspection,AppManager,AgentObservation}.vue` / `display-frame/host.ts` — immutable machine context、native manager/selector、input/focus/bearer分離。
- A7: `scripts/smoke`/`.aidev/config.yml`/`web/tests/{harness,work-inspection-harness}.ts`/browser configs、private scripts — actual server pair/SSH fixture/served assets/恒久smoke/外部target。JS/CSS両生成物をstageし、built外部tracked cleanを必須にする。
- A8: 新registry/bridge/manager/proxy/UI各module名とfile分割はdesign/tasksで確定（現状未作成）。

## 実装時の注意
- original/frozen/稼働PTY/実SSH設定・key・known_hosts・実資格情報は一切変更/接続しない。tool cacheのPython/Node/Rust依存だけを明示し、fixture自身はprivate HOME/PATH/cwdで実行する。
- 資料の旧ID/session/Node frame/poll/alias/保存値を引き継がず、現在Rust APIをnativeな対象選択/認証へ結線する。OS所有とネットワーク上のclaimを同一視しない。
- HTTP proxy/SSH/Unix socketのbyteを通すだけでは、caller owner・WS input grant・Cookie/Host/Origin・current epoch・匿名artifactの問題は閉じない。local/remoteの同一UUID衝突も実fixtureで作る。
- 失敗/取消をremote未実行としない。切断後のknown receiptへの照会可能性はauth owner/remote realmの寿命に依存する。一般sessionの流用や再接続での自動mutation再送を代替にしない。

## designへの申し送り（事実と区別した候補）
- profile保存とlive generationは分け、owner単一/expected version/knownID/public effectを設計する。enabledは接続の意図でありonlineの証拠ではない。
- fixed `soda bridge`のremote commandへfree path/argsを入れず、explicit remote state_dir等の設定をbounded stdin handshakeで渡す案はF11/F12に合う。default旧state探し/旧session推測を追加しない。
- private filesystem socketとabstract＋private endpoint参照は候補。選択は長いstate_dir、identity/peer UID/終了cleanupを照合してdesignで決定する。
- ephemeral bridge caller/realmとinput ConnectionGrant、logout/切断/reconnectの保持/失効を別々に定義する。一般Cookie/tokenの転送、架空AuthGrantを避ける。
- まず通常remote workspace/terminal/構造操作とそのcurrent JSON/WSを確実に結線し、現在service inventoryをexplicit allowlist/対応表へ落とす。artifact/opaque iframeとremote plugin rendererを対応済みと捏造しない。後続T13へ残す部分は台帳へ明示し、このworkのAC5（通常workspace/pane操作）を部分placeholderで置き換えない。
- 数十file見込みのためCore→remote bridge/auth→local SSH/registry runtime→proxy/current consumer→Web/CLIのproducer順の単層分割を検討する。scopeと全15ACは維持し、子だけの成功で親結合を省かない。
