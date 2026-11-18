# 仕様: native SSH machineと現在の操作先

## 概要 / 対象範囲
新規native registry、fixed SSH bridge、remoteの実OS peerに基づくephemeral realm、current HTTP/WSの多重byte channel、local認証付きproxy、native管理UI/immutableなworkspace viewと必要CLIを追加する。producerはCore→remote bridge/auth→local SSH/registry runtime→proxy→Web/CLI。多モジュールの所有/認証境界を変えるためarchitectureを挟み、tasksで単層分割する。

`crates/machines`（新）、serverの`runtime/machines`・`runtime/bridge`・HTTP/WS/lifecycle/Shared/storage、authの狭いephemeral credential、soda bridge/sodactl machine、Vueのmachine owner/管理/selectorとworkspace viewを対象とする。Node互換reader・旧session/wire・初回引継ぎ無し。

## 依拠する既存の事実
- research F1–F4/A2–A4: runtimeはLinuxのみ、StateFilesがprivate namespace/実IOを所有する。CallerGrant/ConnectionGrantはactual AuthService/Clientsへ結び付く。一般IssueSessionはAuthDataへ保存する。
- F5–F8: current HTTPはHost/Origin/body/admission/fixed errors、WSは実connection/run/input fence、transportは実permit回収を持つ。Client.Environment注入は可能だがAppのowner群は同じClientに結び付く。
- F9: artifactはroot-relative bearer pathで、opaque frameのCSPと一般Cookieの扱いが異なる。単純prefix proxyでは全rendererを受入できない。
- F10/F11: SSH追加argvはremoteで空白結合される。fixed commandとstdin設定を分ける必要がある。
- F12/F13: private実OpenSSH/公開鍵/known_hosts/binary往復、Tokio safe abstract Unix＋双方kernel UID＋IO joinはRootが実験済み。F14の実第二UID processは未実行で、formal証拠と混同しない。
- F/UI規範: APG/HTML native dialogと既存WorkInspection/AppManager/AgentObservationの確認/IME/focus/期限後DOMを参照する。各一次出所はresearch.mdに索引化した。

## 設計方針 / scope
- rootに`machines.json`を現在形式で保存する。server単一writerの保存revisionと、現在runtimeのmemoryに限る既知operation IDを分けて持ち、CLIが裏でfileを上書きしたり毎秒pollしたりしない。
- 1 enabled machineにつき実SSH child最大1。no profile/all disabledならSSH/metadata poll無し。onlineはactual bridge helloと未検知切断を意味し、CLI/モデルの準備や実行許可ではない。
- remote commandは常に`ssh ... -- <validated-target> soda bridge`。remote state directoryはbounded stdin handshakeで渡し、remote shell文字列へ入れない。productionは通常のOpenSSH設定/hostkey方針を尊重し、確認の無断承認/パスワード保存/agent転送をしない。
- remote serverのprivate endpoint参照とabstract Unix listenerへ接続し、双方でkernel UIDを照合する。SSH成功だけで操作可能としない。
- private bridgeだけが実peerからephemeral realmを発行する。一般Cookie/tokenを送らず、remote実WSがinput grantを発行する。proxyは構造やscopeを検査し、通常terminal payloadの意味や入力を勝手に書き換えない。
- remote対応はstate/workspace/terminal/構造操作、readonly files（scope/list/read/search）/work inspect-read/agent observeまで。files save/status、apps/extensions/registration/display/settings/artifact/renderer、machine再中継、credential操作はこのbridge roleではunsupported。remote app paneは理由付き表示で実行面/iframeを作らず、管理buttonも告知しない。これらのmachine scope consumerは上位T8/T13の後続へ残す。local既存全機能は維持する。
- remote rendererを透過中継する案はbearer path/opaque origin/CSPの意味を落とすため採らない。remote files writeやplugin等の未提供機能へlocal fallbackしない。AC5の通常workspace/pane操作は実結線し、placeholderで代替しない。

## registry / operation / API
### 保存
`machines.json`はUTF8/64KiB以内、strict root `{version:1,revision:<UUID>,machines:[...]}`。最大32 profile、id/label重複不可。profileのexact fieldsは`{id,label,target,remote_state_dir,enabled}`。id/revisionはcanonical nonnil UUID、全profile idはdistinct。labelは1–128 UTF8 bytes/control無し、`local`と他profile id/labelとの衝突を拒否する。

`target`は512 ASCII bytes以内のHost alias、user@host、ssh://user@host:port。空白/control/引用符/バックスラッシュ/shell metachar/先頭hyphen・password/path/query/fragment/percent encodingを拒否する。userは英数字/._-、hostはASCII host/IP/検証済IPv6、portは1–65535。`remote_state_dir`は4096 UTF8 bytes以内の絶対path、NUL/control無し。空白/日本語はJSONで保持しshellへ送らない。旧session/transport/token/key/args/program fieldを受けない。

missing fileはnew empty native catalog/revisionを作る通常初期化。unknown version/不正shape/不正owner・symlink等は拒否し修復しない。保存は既存StateFiles/atomic IOのprivate 0600/identityとpublic effectを使い、Flock所有を迂回しない。

### 管理
- `GET /api/v1/machines`: actual local sessionでruntime_id/catalog revision/profiles＋live statusを読む。返信128KiB以内。liveに`profile_generation`、status、`connection_id|null`、`peer_instance_id|null`、last_response時刻と固定errorだけを含め、秘密/stderr全文/生remote frameを含めない。
- `POST /api/v1/machines/change`: `{runtime_id,operation_id,expected_revision,change}`（8KiB以内）。operation IDはcallerが送信前に保持するUUID。changeはadd/replace/rename/enable/disable/remove/reconnectのstrict union。add/replaceはlabel/target/remote_state_dir、既存対象はmachine_idを持つ。addのmachine idはserverが一度だけ生成する。
- `POST /api/v1/machines/operation`: `{runtime_id,operation_id}`。同じactual auth ownerの既知IDだけ観測、32KiB以内。createして照会を代替しない。
- `POST /api/v1/machines/cancel`: `{runtime_id,operation_id}`。未commit intentの取消要求。既知保存/起動の巻戻しやremote端末停止ではない。

changeは速く202/既知IDを返し、実probe/save/retireを所有jobで進める。record exact fieldsは`runtime_id,operation_id,machine_id|null,status,error|null,save_effect,cleanup_incomplete,cancel_allowed`。statusはaccepted/checking/saving/publishing/succeeded/failed/cancelled/unknown。save_effectはnone/replaced/unknown。全体64/owner8 record、TTL15分、受付queue8/IO2。status/cancelでTTLを延ばさず、自動poll/retryしない。同じowner/idの同一intentは同record、別intentはconflict。 receipt/dedup tableは永続化せず、runtime_idは実server bootごとに新規UUID（bridge server_instance_idと同一）とする。change/operation/cancelはcurrent runtime_idを先に必須検証し、旧boot参照を新規実行やnot-executedへ変換しない。restart後は旧receiptを復元せず、旧参照をmachine_changedとして表示しcatalogを読み直す。同じ操作を望む場合も新しいruntime/operation IDで明示確認する。machines.jsonには通常のrevision/profilesだけを保存する。

add/replace/enableは実SSH/bridge helloを確認してから保存・公開する。probe失敗で保存しない。renameはlive connection generation/SSHを変更しない。disable/removeは保存の結果を保ち、local child/channel実終結を待ってsucceededとする（remote jobの取消成功とはしない）。同一profileの変更を直列化し、actual probe/save後にもruntime_id/expected revision/対象/取消/期限を再照合する。replaceは成功公開時に旧generationを失効。保存不明/namespace失効時はmachine admissionを閉じてold/newの権限を混在させず、unknownと既知IDを残す。

## private endpoint / OS / auth
- server bootごとに`server_instance_id`とabstract address `soda-bridge-<UUID>`を生成する。private state rootの`bridge.json`（4KiB/0600、strict `{version:1,server_instance_id,address}`）をStateFilesのchecked parent/atomic IOで公開する。長いstate_dirでもsocket pathname長を増やさない。bootのlive endpointであり通常domain IDやcredentialを移行/復元しない。
- `soda bridge`はstdoutをprotocol専用、stderrは固定code/有限診断だけにする。最初のConnect frameからremote_state_dirを得てprivate owner/metadata/非symlink/identity/currentを検査し、endpointを読む。safe Tokio abstract connect後、peer UID＝private root owner＝current UIDとhello instance一致を確認する。server accept側もactual kernel peer UID＝StateFiles ownerを必須にし、UID/PID/grantをwireから指定させない。
- endpointのstale native recordはserver lock取得後だけ新instanceへ置換する。unknown/不正formatは拒否。終了ではlistener/child/virtual IOを実回収してから自分のendpoint identityだけを削除し、他fileをunlinkしない。cleanup失敗をcompleteにしない。
- authへruntime-onlyのBridge credential domainを追加する。通常Secretの文字列/parse/verifier/保存形式は現行のまま。内部Bridge Secretは型/tagとverifier domainを分け、private factoryだけが生成する。同じexposed文字列を一般Secret/Cookieとしてparseしても認証できない。Cookie build_setもBridgeを拒否する。Bridge verifier/secretはAuthDataやcatalogへ保存しない。
- AuthServiceはbounded ephemeral bridge mapを持ち、loaded/blocked/credential generation/realm期限をverify_sessionとsession_owner_currentでも照合する。normal memo/永続session枠を流用しない。reset/fault/shutdown/realm closeで実RevocationSinkへ通知し、deadlockを避けてstate guard外で通知する。
- private HTTP connectionだけが`Shared`のbridge_actor付きviewを持つ。既存session helperはその実actorから内部Bridge Secretを取得し、一般TCP/HTTPではCookieのみを使う。request body/headerからactor overrideを作らない。各broker/CallerGrant/Clientsは実Bridge Secretを同じAuthServiceで照合する。
- roleはsummary（state_read/pingのみ）とterminal-client（後述allowlist）。private routerのouter guardでrole/path/method/Host framingを検証してから、known internal Hostへ正規化し既存HTTP admissionへ入る。Origin/Cookie等のcaller headerを権限の根拠にせず、一般login/logout/credential/再中継routeを閉じる。実WS ClientLease/ConnectionGrantはremote自身が発行する。

## realm / channel / reconnect
- SSH linkはOS peer認証済みのmultiplex接続であり、個々のlocal auth ownerとは別。Aはactual local CallerGrant owner＋machine/profile generationごとにBのterminal realmを保持する。summary realmと混ぜない。Bはrealm UUID・ephemeral Bridge Secret・256bit専用resume capabilityを発行し、一般Cookie/tokenを返さない。
- resume capabilityはSSH暗号化channel内とA/Bの有限memoryだけに保持し、browser/URL/log/fileへ出さない。Bの同instance/同realm/同UIDでdetachedのときだけresumeし、live realmの二重attachmentを拒否する。absolute TTL24h、disconnect grace60秒。resume tokenはそのrealmの寿命内で固定し、ACK喪失で別realmや別ownerへ作り直さない。再接続は状態/能力の再確立だけで、失敗した操作/入力を再送しない。
- A logout/disable/remove/target変更は該当owner/realmを閉じる。切断中でclose未達でもAはcapabilityを破棄しBはgrace満了で失効する。remote B restartはnew instance、A restartはresume memory無しのため旧能力を再利用しない。BのPTY/受理済み仕事をstopしない。
- Aのscope leaseはUUID、owner、machine/profile_generation、physical connection/peer instance/realmに結び付く。`POST /api/v1/machines/open`の`{machine_id,expected_generation}`で実online/currentを確認して得る。browserに渡るのはscope lease UUID/current metadataだけで、B resume/credentialは渡さない。logout/登録・peer世代変更で失効する。
- channelはrealm配下の1virtual HTTP/WS byte stream、UUIDを再利用しない。Aのscope/owner/root sessionからのみopenでき、caller指定PID/任意program/任意remote URLへ拡張しない。

### wireと予算
- binary header36bytes: magic SDB1(4)、kind u8、reserved zero(3)、payload_len u32BE、channel UUID(16)、送信方向global sequence u64BE。sequenceは1から連続、overflow/unknown kind/nil ID/予約field/length/旧versionを拒否する。link controlもactual nonnil link UUIDを使う。
- payload上限16KiB、control JSON上限4KiB/depth4/64nodes/strict keys/UUID/enum/duplicate拒否。Connectだけ8KiBでstate_dirを受ける。HELLO/realm open-resume-close/channel open-ack/data/window/close/ping-pongを明確に分ける。unknown channelや過去sequenceで新しい仕事を作らない。
- 1link16channel、per-channel各方向credit64KiB、1data chunk16KiB、credit超過/二重返却/overflowを拒否する。WINDOWはactual downstream consume分だけ返す。fair writerは各channel1chunkずつ、control queue128/合計512KiB以内。in/out受信queueはcreditで合計2MiB/link以内、lazy allocation。
- catalog32/active SSH4、connect並列2/待ち8、connect10秒＋hello5秒、Unix connect/hello5秒、channel open5秒。1profile同時child1。B bridge physical8、全virtual HTTP/WSは既存transport64枠も共有し、realm global64/perlink16。inactive/空のtableにpollを置かない。
- link ping15秒/last-response silence45秒。再接続backoff1→2→4→…→60秒、60秒healthyでreset。config poll無し、metadataは実state_changedのみで端末購読無し。one summary stream/link、workspace label/id/tab/pane件数だけ（64workspace/32KiB/profile、global128KiB）。proc agent状態やhistoryを背景pollしない。
- HTTPはrequest/response各4MiB+8KiB、headers16KiB/64以下、URL512bytes/query無し、元route body上限も維持。JSON control/callback/frame上限を相互に代用しない。WS incoming user16KiB、remote端末のframe1MiB/transaction16MiB、既存の状態と応答のJSON textは4MiB+8KiBまで保持し、binaryは1MiBまで、既存ACK/visible/run fenceを維持する。

## proxy / scope / error
- local browserはAへ通常Cookieで接続する。`/api/v1/machine-channels/{scope_id}/ws/{connection_id}`と同prefixのcurrent API proxyだけを使い、Aはactual owner/registry generation/peer instance/realm/currentを入場・送信・採用時に検査する。local Cookie/Authorization/Origin/Hostをremoteへ転送しない。scope UUID自体は認証ではない。 発行時の物理接続IDをHTTPの `Soda-Machine-Connection-Id` とWebSocketパスの末尾 `connection_id` で指定し、Aが異なる物理接続に入場させない。末尾のIDはAが消費し、Bへ転送しない。
- BへはMuxStream上のcurrent HTTP/WSを通す。Bのprivate actor viewとremote actual input grantを使い、HTTP body/inputを勝手に再構成しない。A proxyはresponse Set-Cookie/redirect/CORSを転送せず、fixed status/content-type/no-store/有限bodyだけを返す。root route escape、percent-encoded path/斜線/../query、未知method/namespace、再machine proxyを拒否する。
- allowlist: state/session確認、workspace create/delete/operations、pane info/status/start-stop-resize、native WS state/pane subscribe-unsubscribe-ACK/input/ping、files scope/list/read/search、work inspect/read、agents observe。summary roleはstate/pingだけ。session確認はAのactual authを用い、credential操作をBへ送らない。remote capabilitiesはこの実allowlistだけを告知する。
- Aの一般local WSにはmachines_subscribe/unsubscribeとbounded machines_changedを追加する。既存welcomeは変えず、明示subscriberにだけ一覧を送る。B private WSではmachine再購読を拒否する。
- A HTTP root sessionからremote scopeを使うときもreadonly requestを入力grantに変換しない。Soda-Connection-Id等が必要な操作は、B actual welcome由来の値をBが同realmで照合する。
- 入場前は400 invalid/401 auth/404 missing/409 generation conflict/429 busy/503 unavailable。チャネル開始のACKや台帳の状態が不明でも、HTTP DATAを送信していない要求は503 machine_unavailableを返す。Bへbytesを送った後の切断/期限/取消、または副作用を伴う操作のBが汎用5xxを返して結果を判別できない場合は502 machine_outcome_unknownとし、未実行と断定する409へ落とさない。Bから完結した既知responseは元のstatus/固定errorを保つ。Clientはmutation unknownを再送しない。SSH stderrは上限8KiBで破棄/固定分類し自由文をAPIへ返さない。
- malformed/bad remote/timeoutはそのlink/realmへ閉じ、local server/別machineをfaultにしない。local catalog保存の不明/unsafe namespaceはmachine admissionを閉じて結果不明を残す。accepted IO/child/channel/creditはcaller futureが消えてもgroup ownerが実join/drainまで保持し、終了Reportはそれを待つ。

## Web / CLI / 操作
- root account/machine ownerとworkspace session viewを分離する。scope immutableなEnvironmentを持つviewを明示machine switchで切り替える。keyはmachineと必要なpeer scope世代で、背景一覧更新/label変更/単なるsnapshot更新では変えない。remoteとlocalが同じUUIDでもmodel/store/input ownerを共有しない。remote filesはreadonly viewとしsave/編集shortcutをowner/view双方で提供しない。PJ未設定なら既存の理由を示し、remoteの非対応AppManagerやlocal設定へ誘導して代用しない。
- root headerの「接続先」からnative管理dialogを開く。見出し初期focus、native inputで名称/SSH宛先/remote状態フォルダ、確認画面の取消をdefaultとし「接続して登録」を実行する。行で接続理由・更新/無効/削除/既知IDの状態確認を表示し、pending同操作を重ねない。profile秘密/transport fieldを利用者の入力に出さない。
- machine pickerはnative select/button、現在PC・接続先・workspaceを明示する。未接続/無効行は理由付きで選択/入力しない。外からの切断/無効化では入力停止した現在scopeを示し、明示「このPCへ戻る」で切り替える。自分のdisable/remove確認でlocalへ戻ることを選んだ場合だけその選択を実行する。
- scope切替前に現在viewのdirty draft/未確定操作を照合する。未保存の破棄は明示確認、未確定の操作は成功/取消済みにせずknown IDと元machineを有限root ledgerへ残す（全体64/15分、本文/secret無し）。「戻る」をdefaultとし「未保存を破棄して切替／結果確認を保留して切替」を区別する。old owner.disposeは実promise settlementを保持し、old resultで新viewをopen/focusしない。
- 管理dialogのTab/ShiftTab循環、native Enter/Space、IME中Escape保護、copy/paste/wheel境界を既存patternで実装する。閉じるとcurrent openerまたは現存headerへ戻り、通信更新でfocusを動かさない。他modalと同時に開かない。背景machineの更新でactive terminal DOMを作り直さない。
- `sodactl machine list/add/replace/rename/enable/disable/remove/reconnect/status/cancel`はlocal actual session/known IDを使う。scope内の`--machine UUID`はcurrent stateとpane readの最小導線から接続する。ambiguous/古いIDをlocalとして解決しない。全CLI/TUI完成は上位T9へ残す。

## ドメイン / 検証 / 後続
新規UUIDと通常保存を保ち、IO/SSH child/失効通知/HTTP-WSの実終結を所有する。secretのdomain separationはmemory内の現在権限であって旧形式を受ける互換処理ではない。general session保存のhash/schemaは不変更。追加unsafe不要。

重要taskをtaskcheck、doc/test-onlyはcross、最後は別context fresh finalと修正再点検。private actual SSH二server/CLI/PTY/served JS-CSS一致、同UUID衝突/peer restart/slow/malformed/backpressure/EOF/known receipt/current切替を検証する。OS UID判定はkernel由来だけで行い、mismatch拒否の実Unix経路/guard変異を検証し、actual別UID process試験と期待owner差替え試験を区別して記録する。研究positiveだけでAC3を合格にしない。恒久smokeはcommitted外部worktree/独立target/private HOME・SSH設定で実行する。原repo/固定参照/実SSH/key/known_hosts/稼働環境は不変更。

remote app/display/artifact/write consumer、reverse/委譲、operator/claim/remote_work/task.prompt、desktop/残T8〜T13/他OS/正式性能は後続台帳へ残す。このworkだけで全machine連携/全移行を完了にしない。

## 受け入れ基準との対応
- AC1: actual local sessionの管理intent/既知IDとStateFiles private IOからnative catalog/UUID/revisionを保存し、strict readerと通常restart/変更/disable/removeを検証する。
- AC2: private OpenSSH/known_hosts/公開鍵/real remote soda bridge/serverのhelloとEOF/epochを入力にactual statusを検証する。
- AC3: actual kernel Unix credentials/checked private endpointとRoot/B AuthServiceからbridge actorを作り、一般Cookie/domain/parser/Host-Origin/roles/logoutの拒否を実HTTP/WSで検証する。
- AC4: actual local CallerGrant＋catalog generation＋physical link/peer/realmとB実WS lease/pane/runを入力に、同UUID/old generation/late/switch/変更の拒否を検証する。
- AC5: actual two-server/SSH/remote workspace・PTY・構造操作のcurrent responseと入力/resizeをserved machine view/追加CLIから確認し、local既存回帰も通す。
- AC6: 実frame長/seq/credit/consume/queue/child/owned jobの入力で、finite budget/悪いpeer/slow reader/取消/drainと未選択metadata-onlyを検証する。
- AC7: 実A shutdown/disable/remove/切断とB direct state/PTYを入力にremote非停止、new peer instance/旧grant拒否/通常保存/realm graceを確認する。
- AC8: actual hello caps/role/lease factoryと公開APIから、後続へ渡すcurrent handle/非対応provider非告知を検証する。
- AC9: task別actual guard変異/build/指定FAILED/元bytes復元、関連回帰、独立checksとcommitted外部target恒久smokeの実出力で判定する。
- AC10: native docs/CLI help/台帳と実検証結果からOS/依存/SSH信頼/未完了scopeを記録し、正式PSS/CPUや全移行完了に広げない。
- AC-I1: actual root header/管理dialog/current machineの開閉・失敗理由・起点復帰をserved DOMで確認する。
- AC-I2: actual change/current scope/draft/known operation IDから確認/取消/unknown/切替を検証し、再送や暗黙local fallbackをしない。
- AC-I3: 実keyboard/IME/clipboardをnative controlsへ入力し、登録/選択/確定/退出をbrowserで確認する。
- AC-I4: actual opener/current focusと遅延SSH/HTTP/metadata/消失を入力に、focus非奪取とfallbackを確認する。
- AC-I5: actual browser送信frame/PTY受信記録/terminal DOM identityから、管理キー・paste・wheel非漏洩と背景更新非再生成を確認する。
