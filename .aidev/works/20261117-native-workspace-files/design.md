# 仕様: current PJファイルの読込ticketと保存

## 方針 / 依拠する事実
requirements全12ACを実装する。research F1/F2/A1/A2のpersistは設定向けprivate defaultを維持し、PJ用の明示policy/listing/元mode保持だけを局所追加する。F4/A4のSource publicationへworkspace PJ epochを加える。F5/A5のactual caller能力をprivate共通moduleへ移し、appと新file serviceが同じsession/current Clients検査を使う。F6のOperationPool/Context/effect/cleanupを再利用する。F7の元機能は機能調査だけで、current wireを直接定義し旧aliasを持たない。

## データとcurrent API
全entity/ticket/scope IDはcanonical nonnil UUID、server発行。時刻はepoch ms、epochは正のsafe整数。strict snake_case/未知key拒否。pathはUTF8で4096bytes/64components以下、`/`区切り、絶対/空component/`.`/`..`/NUL/control/backslash/colonを拒否する。list/searchのrootだけ空文字を許す。`.git`（ASCII case insensitive）と`.soda-tmp-`始まりのcomponentを全操作から除外し、configured/canonical root自体がGit管理領域内なら拒否する。

HTTPは認証session用（将来CLIも使うため架空GUI grantを要求しない）。既存Host/Origin/TLS/session middlewareと、namespace別preflight/body limitを使う。すべてPOST JSON。
- `/api/v1/files/scope`: `{workspace_id}` → `{scope_id,workspace_id,project_dir,expires_at}`。project_dirはそのworkspaceが明示設定した利用者向けpathだけ。実root identity/canonical内部pathは返さない。IOでrootを検証し、同Source PJepoch/実callerを再検査して有限scopeへ登録する。既存callerの同workspace/epoch/rootidentity scopeがあれば期限を延長せず再利用する。
- `/api/v1/files/list`: `{scope_id,path}` → `{path,entries:[{name,kind}],limited,skipped}`。kind=file/directory、literal nameだけ。directory先、次にUTF8 byte順。読めない/リンク/特殊/非UTF8/禁止名はskipとして数える。完全でない一覧を完全と表示しない。
- `/api/v1/files/read`: `{scope_id,path}` → `{document_id,path,text,version,writable,expires_at}`。document_idはその実読込のserver-known ticket。versionはSHA256 lowercase64hex。metadata/identity/ctime/nlink/modeとhashをserverだけが保持する。writableはnormal/singlelink/current UID/no special permission bitsを満たすときだけtrue。readでもsinglelink/UTF8/NULfree/sizeを要求する。返したtextとmetadata/hashは同一stable read。
- `/api/v1/files/search`: `{scope_id,path,query,mode,case_sensitive}` → `{matches:[{path,line,snippet}],limited,skipped}`。mode=name/text。queryはnonempty256UTF8bytes以下、regexpではない。nameはrelative fullpath部分一致でline/snippet=null、textは1始まりの行と最大500UTF8bytesのsafe境界snippet。大小無視はUnicode lowercase（locale依存無し）。
- `/api/v1/files/save`: `{document_id,text}` → `WriteStatus`。既存の未消費・期限内・writable ticketだけを一度受理しqueuedにする。scope/path/versionをcallerから上書きさせない。再呼出しは同recordのstatusだけを返し、別textへ差替え/実行しない。受付前のbusyはticketを消費しない。readをしていない/期限切れ/消失ticketから新しい保存を作らない。
- `/api/v1/files/status`: `{document_id}` → `WriteStatus`。認証と元session ownerは必要、workspace消失/epoch変更でも既知の受付結果だけは読める。新しい保存/再読込はしない。

`WriteStatus`はexact `{document_id,path,state,effect,cleanup_incomplete,error,version}`。state=idle/queued/writing/committed/saved/failed/cancelled/unknown。effect=none/replaced/unknownでcleanupは独立。versionはsaved時の保存text hashだけ、それ以外null。idle/queued/writing/committedはerror=null、savedはeffect=replaced/error=null/cleanup=false。failedは固定errorあり、cancelledはprecommitでeffect=none、unknownは`file_result_unknown`。cleanup失敗後のeffect=replacedはfailedとして保持する。committedは権限のlinearizationを通ったことだけでeffectはまだnone、保存成功と扱わない。

固定error/code: file_invalid/file_not_found/file_unsupported/file_changed/file_stale/file_busy/file_cancelled/file_io/file_internal/file_timeout/file_result_unknown。401未認証、404不在/別owner/失効ticket、400不正shape/path、409競合・stale・非対応file、429過負荷、503停止/unsupported OS、504 readonly deadline。診断は固定文とcodeのみでraw OS error/file content/内部path/tokenを含めない。write自体の失敗はHTTP成功statusに内包して既知recordへ残す。APIの受付後の通信断/timeoutはclientのOutcomeUnknownでありstateを勝手にcancelledへ変えない。

## FS契約 / primitive再利用
Linux対応から始め、非LinuxはUnsupportedを明示する。configured rootはabsolute→canonical→root descriptor dev/inodeをpin、relative componentはNOFOLLOW/NONBLOCK/CLOEXECのdirectory descriptorで一段ずつ開く。rootの明示symlink設定はcanonical identityへ固定し、relative symlinkはすべて拒否する。各parentを同descriptor/contextで保持し、結果返却前と保存predicateでroot名/全parent chain/current identityを確認する。scopeにはroot identityと元project設定/PJepochを持つが、操作のない間にFDを保持しない。

persist Metadataにnlinkを加える。BoundedFileのstable readとmetadata equalityで読込前後のidentity/type/uid/mode/size/mtime/ctime/linksを確認する。新ParentDir policyはexpected_uid/forbidden_modeの明示値を保持しchildへ継承、既存openのprivate/currentUID/forbidden022は不変更。PJ policyはdirectoryにOSが許すアクセスを使いgroup writableも勝手にchmodしない。bounded descriptor listingはOwnedFdを安全なnix wrapperで複製し、同directoryからliteral namesを取得してContext deadlineと件数/bytes上限を守る。raw FDをpublicへ出さず、新unsafeを導入しない。

read ticketはmetadata/hashのみを保持し、text/FDは保持しない。save actual workerは同root/chain/fileを開き直し、全metadataとstable contents hashをticketへ照合する。`PreparedWrite`は新しい明示mode入口で元mode0777を保持、既存prepareは0600のまま。保存対象はcurrent UIDのsinglelink通常file/special bits無しだけ、ownerは変わらない。時刻は保存で更新、ACL/xattrs等の完全保持・fsync電源断耐久性はこの版の保証外としてdocsに明記する。

tempは既存private0700/dataから作り、最終predicateでfile/hash/parentsを再確認しcurrent guardでcommitを記録してからrenameする。全guard内は値の検査とjournal遷移だけ、filesystem IO/await/通知/最後のFD dropは外。commit前にscope/PJ/root/許可が失効した保存はしない。commit後の失効やcaller取消は受付済みrename/cleanupを最後まで所有する。実effectとcleanupが確定するまでsuccessにしない。

外部プロセスの最終file検査→rename間の変更をOSの一般renameでCASできないため完全排除は保証しない。同service同時保存はwrite gateで直列化し、同じread ticket/versionや古いhashでは二重上書きしない。PJ名を置換する外部writerとの最後のraceもpin/再検査で縮めるが、同OS userのprocessをsandbox化するものではない。

## 権限 / scope / PJ epoch
Sourceがworkspace_id→(明示project string,epoch)をdocumentと同publicationで持つ。project変更/解除/削除・復活でepochが進み、focus/layout/他workspaceの変更では進まない。同じ値へ戻しても旧epochを再利用しない。server再起動はscope/ticketを復元せず、旧UUIDから新規保存しない。通常session documentは従来どおり保存/復元する。

scopeは元session verifier/実CallerGrant、workspace UUID/PJepoch/rootidentityを記録する。scopeが権限を持つbearerではなく、各受付/IO返却/commit時にactual caller・Clients・Source current PJepochを確認する。Source publicationの一時競合はbusyであり、真の失効と混同してscopeを破棄しない。statusは同ownerの結果観測だけなのでcurrent PJ不在でも許す。認証秘密の生値をDTO/logへ出さない。元apps CallerGrantは一般名へ移し同じcheckを利用し、app grantsの意味を変えない。

## 資源 / 所有 / lifetime
- text512KiB以下、NUL無し/strictUTF8、emptyは許す。返却text/versionはbyteから生成しBOM/改行を勝手に正規化しない。JSON request/replyは3MiB+16KiB以内、depth6/nodes20000（list最大2000行の有限値に合わせる）。save textはdecode後512KiBも検査する。read/list/search小requestは16KiB/64nodes/depth3。
- list2000 entries/相対name総量128KiB、search100結果/visit5000/depth24/5秒。searchは`.git`/node_modules/private temp/linksをskip、binary/過大/不可読/不正pathをskipしてskippedを数える。deadlineや訪問/bytes/depth上限はlimited=trueとする。errorを空の完全成功へ変換しない。
- scopes64全体/8session、documents128全体/32session、TTL15分。terminal save receiptもTTLまで上限へ含む。accepted nonterminalはTTLで削除しない。scope/ticketの期限は読み返しで延長しない。save contentは最大512KiB×8待機＋2activeに有限化し完了後dropする。ticket metadata/payloadをguard外へ移してdropする。
- service queue8、blocking OperationPool2、同時write1。受理前reserveに失敗はbusy/非消費。workerはprivate queue/JoinSetで最大2owned jobsを進め、write laneをひとつに保つ。readonly（scope/list/read/search）は受付からqueue待ち込み5秒、save precommitは受付から10秒。workerは残時間をContextへ渡し、queue内で期限超過ならIOを開始しない。list/searchは実IO開始から4秒とhard deadline1秒前の早い方をsoft cutoffとし、そこで走査を止め、残時間でroot/parents/current guardを再検査できた部分結果だけlimited=trueで返す。read/scopeまたは最終再検査が5秒を超えた場合は504/file_timeoutの固定error、read/scope成功DTOは返さない。list/searchも検査済み部分結果を作れなければ同じ504であり空の完全成功にしない。実blocking IOがkernel内で遅れたらreadonly caller待機だけ504で終え、writeはknown document_idの手動statusに残す。いずれも実workerのFD/permit/StateFiles leaseはsettlementまで保持し、readonly timeout後に同じ要求を自動再送/蓄積しない。
- HTTP caller futureはreply observerだけ。停止時は新受付を閉じ、queued/read/precommitへcancel intent、既commitは実rename/cleanupまで待つ。owner自身のJoinSet/monitorをshutdownまで保ち、終了deadline超過ならIncomplete。StateFiles namespaceをactual blocking closureも持ち、実IOの途中で別serverに所有を渡さない。Drop/worker panicを保存無しと断定しない。

## UI / 入出力とfocus
workspace toolbarに「ファイル」button。明示PJ無しは理由を表示し起動しない。native modal dialogにPJ/path、directory list/展開buttons、name/text切替とcase checkbox、検索入力、結果buttons、閲覧/編集textarea、保存/破棄/再読込/閉じるを置く。独自ARIA treeではなくnative button/listのTab/Enter/Space。検索結果lineへ移動し、内容と相対pathを示す。

開くと見出しへfocus、Tabはnative modal内、閉じると現在で可視のtoolbar起点へ戻す（無ければcurrent workspace見出し）。late resultはscope+local generationを照合し、別inputや遅い一覧/検索でfocusを動かさない。request実行中に無関係なWS通知で再読込しない。scopeが変わったら旧resultを現画面へ流さず、新scopeを明示的に開き直す。dirty draftは古いscopeのものとして保持し、別PJへ自動保存しない。

編集と保存は明示操作。dirtyでfile移動/再読込/閉じる/Escapeは「編集を続ける」「破棄して続行」のinline確認をdialog内へ出し、編集を続けるを初期focus。確認取消は元textareaへ戻す。保存中はtextarea/切替を無効にしてdraftを保持、同ticket再送無し。unknownはknown document_idを表示し手動statusだけ、失敗/競合はdraft保持と明示再読込/破棄。確定savedなら新しいread ticketで読み直して次編集を可能にするが外部の変更を成功した自分のtextと断定しない。read新結果が自分の保存内容と異なる場合は外部更新を表示する。ページ再読込/閉鎖前のdirtyはbeforeunloadで通知し、自動永続化しない。

Ctrl/Cmd+Sは編集中だけpreventDefaultして一回保存、composing入力は保存/退出へ使わない。Enter/矢印/貼付はtextareaのnative、Escapeは閉鎖前確認。dialog上のkey/wheel/pasteを既存PTYへ漏らさない。iframeへmodalを登録せず、既存display/appのcurrent focus検査と共存させる。

## 異常系 / 検証
実FS race/FIFO/symlink/hardlink/mode/UTF8/limitsとreal descriptor一覧、実auth/PJ epoch/ABA/保存permission/current guard/queued/commit/cleanup/unknown/shutdown/leaseはbarrierで観測。SDK成功や架空secret/grantでactual providerの証拠を作らない。Browserでは実server/private state/PJと実DOM/自身framesでdirty確認/競合/保存/late focus/PTY非漏洩を判定する。各重要guardを一箇所変異→actual rebuild/named FAILED→source/bundle exact復元、変異中は他edit/build/review無し。外部committed独立targetの恒久files smokeを追加する。現行suiteは無関係な二重実行を避けscope別のunionで数える。

## 受け入れ基準との対応
- AC1: actual caller/Source workspaceepoch/scope/root
- AC2: pinned parent chain/strict path/stable read/nlink/mode
- AC3: finite listing/search/owned IOと既存PTY
- AC4: read ticket単送信/current hash/actual effect/unknown/status
- AC5: owner/queue/commit/shutdown/namespace lease/redacted errors
- AC6: current API/served modal
- AC7: negative/外部smoke/cross/fresh finalと上位残機能
- AC-I1: UIの開閉/dirty確認/相対pathと検索行
- AC-I2: dirty確定取消/unknown/競合draft保持
- AC-I3: native keyboard/textareaの通常入力
- AC-I4: current focus/late scope世代
- AC-I5: PTY隔離/key/wheel/paste非漏洩

## 残scopeと分割への申し送り
Git/machines/remote/operator/task.prompt/desktop/TUI/CLI全体/T13全UI/他OS/正式性能/配布は上位未完了。初回移行/旧API/alias/compat本体追加無し。primitiveとpure file Core→actual runtime/Source/auth/owned IO・HTTP→Vue/実browserの3境界で単層splitする見込み。各子の単独検証と親の全結合を分ける。
