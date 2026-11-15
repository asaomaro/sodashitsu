# 仕様: 現在登録文書の安全な編集API

## 概要
保存core（01-store）とcontroller/HTTP（02-api）を親契約で結ぶ。現在形式の単一Entryを追加/置換/削除し、文書全体のversionを確認して他Entryを保持する。画面の既知workspaceからserverがproject rootを確定し、bodyのpath/rootを受けない。既存のcontrols API/Vueの応答は変えない。Vue editorは後続leaf。

## 設計方針
- 既存bounded OperationPool/WriterGate/WriteOperation/WriteTicketとpinned dirFD/atomic/LockLeaseを再利用し、ConfigEditStoreだけを追加する。
- 競合はファイル全体の内容・identity・permissionとtarget bindingで検査。Entry digestとは別のSourceVersionを用いる。File effectとprocess権限/回収は別の状態として説明する。
- parentで契約を固定し、子01は保存機能と単体実IO、子02は実画面/HTTP/実peer、親は結合・外部smoke/fresh finalを扱う。

## 対象範囲
- 01-store: persist/file.rs・atomic.rsと必要なfixed error、registration/Document編集plan、新store/edit.rsとStoreError、現在consumerの網羅的error分類、実file/store試験。
- 02-api: controllerのtarget束縛/公開編集、Host queue/有界journal descriptor、HTTPの新経路と限定body上限、実peer/失効/停止/文書。
- 既存UI/CLIのwireや初回引継ぎ/旧形式readerは変更しない。

## 依拠する既存の事実
research F1–F14とA1–A6を索引とする。ConfigStoreは読取のみ（store/config.rs）、Documentはpure/immutable/current64KiB（registration/mod.rs）、ParentDirはdirFD/current identity検証・PreparedWriteは0600/no-fsyncの無条件replace（persist/file.rs/atomic.rs）、WriteTicketは既存trackerがIO/完了時刻を所有（controller/actions.rs）。Registryは既知workspace/rootの現在bindingを持つが別getterのjoinは原子的ではない（model.rs）。Hostはqueue8/journal32、HTTP共通body8KiB/5秒/handler10秒、旧Vueはstrict response（runtime/extensions*.rs/http.rs/web/src/extensions.ts）。

## 保存coreのインターフェース / 値
### Current model
- `RegistrationEdit`は`Add(Box<Entry>)`、`Replace { id, entry: Box<Entry> }`、`Remove { id }`。constructor add/replaceは検証済みEntryを受け、payloadをBoxへ所有する。IDは現在のASCII1–64。Replaceはentry.id=id、ID renameはせずadd/removeを明示する。
- `Document::plan_edit(scope, edit)`はnew Documentを返し、Add重複/Replace・Remove不在/scope不一致を拒否。他Entryと配列順を保持する。新規空文書もschema1/extensions[]。canonical合計64KiB/16件と既存Entry検証を通す。
- identical Replaceはchanged=falseで元bytes/modeを変更しない。最後のEntryの削除は空の現在文書を保存し、ファイルをunlinkしない。pure検証/inspectは実行を起こさず、明示保存後のuser登録は通常のenabled/判断で実行対象になる。

### TargetとSourceVersion
- 低層`ConfigLocation`はUser{directory:PathBuf}かProject{root:PathBuf}のtrusted Rust値。controllerのみが現在state directory/Registry bindingから生成し、HTTPはPathBufを受け取らない。
- `SourceVersion`はlowercase hex64桁のopaque SHA256値。domain prefix、scope、実OS path bytes、root/parent identity・uid/mode、fileのmissing/present、presentならdev/inode/uid/mode/len/mtime/ctimeとraw bytesを含む。lock/temp作成で自ら変化するdirectory mtime/ctimeは含めない。
- source stampの内部情報は非公開。inspectはvalidated Document/exists/versionを返し、raw fileのDebug/エラー露出はしない。nonUTF8 user pathは実PathBufのまま扱い、HTTPの保存先表示だけlossyにする（その文字列でIOしない）。project rootは既存resolverのUTF8制約。

### ConfigEditStore
- `inspect(location)`→既存poolの`Operation<StoreResult<ConfigSnapshot>>`。現在文書/exists/version、または固定のinvalid/unreadable/unsafe分類。missing fileは現在空文書でversionを返す。user directory自体は既存private state directoryを要求する。
- `edit(location, expected_version, RegistrationEdit)`→既存`WriteOperation`。共有WriterGateとhost pool、通常2秒deadlineを使う。File effect/cleanupを既存monitorから失わない。
- StoreErrorへconfiguration_invalid/configuration_unreadable/configuration_unsafe/configuration_changed/entry_exists/entry_missingに相当する固定分類を追加する。既存consumerの網羅的分岐は更新するが、controlsのstate/approval操作が新分類を返すようにはしない。

## 安定read / child初期化 / 条件付きcommit
- BoundedFileに同descriptorのread前後metadataを比較する安定readを追加。inode/len/stamps等が変化したら失敗し、破れたJSONをvalid snapshotと扱わない。read自体はlockやdirectoryを作らない。
- ParentDirにpinned parent直下のbasenameをO_NOFOLLOWでopenするchild操作と、missing時は非公開nonce名をmkdirat(0700)で作成してFD/identityを確保し、no-replaceで公開する操作を追加する。parentのidentity/context/uid/modeを検査し、既存symlink/非dir/他uid/mode022は拒否する。既存dirをchmodで修復しない。
- project root/祖先の既存read安全条件を確認した上で、編集するroot/.soda/fileはownerとmode022の書込安全条件を満たすことを要求する。read可能なgroup-writable projectでもこの編集APIがunsafeを返す場合がある。新しいconfig fileはPreparedWriteの0600。既存fileのgroup/other-writeは拒否し、読取公開だけの0644等は変更保存時600となる。
- .sodaがmissingなら、元root/child-missing stamp一致の後pinned rootから作成する。作成者である場合だけ自分が作ったchild identityをcommit時期待値へ採用し、他者が先に作った場合は競合として再読取を要求する。新しい空.sodaは通常の初期化であり、後のfile保存失敗時も残ることがある。file effect=noneはconfig file未置換の意味であり、directoryが存在しない保証ではない。temporaryは別に所有/回収する。
- 書込は実child parentのextensions.json用cooperative LockLeaseを取得し、現在snapshot/versionを比較、plan/canonical制限、PreparedWriteを行う。commit直前にもtarget名/identity/content/versionを再検査し、異なる文書を上書きしない。
- PreparedWriteに`commit_with_check(context, lease, mode, check)`を追加。既存commitは従来のreplace用途として維持。checkはContextがcommitをclaimした後、rename直前に実行する。condition不一致はfixed ConditionChanged、effect noneで返す。現在のtargetを開き直したmetadataが安定readのdescriptorと一致することも検査する。
- modeはReplaceとCreateOnly。missing fileへのCreateOnlyはLinux renameat2(RENAME_NOREPLACE)を使い、check後に別fileが作られても上書きしない。EEXISTはcondition failure/effect none。Contextの通常effectは単調更新のままにし、commitが最初にNoneからUnknownへ移した場合だけ、OSがno-replace衝突を確定した専用分岐でNoneへ精緻化する。既にUnknown/Replacedだった効果は消さない。他のrename失敗は既存と同じく保守的effect unknown。対応しないbackendは拒否し、無条件replaceへfallbackしない。現在利用するnixのrenameat2はLinux GNUで提供され、他targetの新規child公開はUnsupportedとする（既存childのopenはそのLinux backendに従う）。
- 既存fileの無協調な同OSユーザーによる最終check後の変更まで原子的に封鎖する保証はしない。cooperative writersは同lockで直列化し、通常の手動変更はversion/commit直前検査で検出する。OS sandboxやfsync durabilityの保証は加えない。

## Controllerとrunの所有
- 公開selectorは`RegistrationTarget::User`か`Project { workspace_id: UUID }`。Registryの一つのfence lockで現在workspace/folder/root bindingを確定する。root未解決はunavailable、非project/不在は拒否し、cwdやbody pathへfallbackしない。
- inspectはtargetを捕捉してpoolへ読み、読取自体はpublish/reload/dirtyを起こさない。domain watchによる通常の追従は従来通り。
- edit入口はscreen確認、current target/entry shape、operation permit、Registry.admit_write内のtarget binding再検査→ConfigEditStore.startの順。admit_writeの既存prune条件と新しいedit binding条件を区別し、IOをfence/state lock下で行わない。accepted IOは確定したrootを保持し、後のworkspace移動で別rootへretargetしない。
- 同じ単一write slotと既存trackerで開始/取消/commit-in-progress/実完了を所有し、完了後に実設定をreconcileする。screen/sessionはHTTP/dequeue/effect ownerの受理直前で検査し、受理後のcaller切断を保存取消成功と扱わない。
- Replace/Removeは対象runだけを受理後isolateする。Replaceが現在desired Entryと同一なら不要なisolateはしない。Addは既存runを止めない。古いfile version等で保存が失敗しても、対象runが一時停止/再起動した可能性を説明する（file effect noneとprocess無影響を同義にしない）。その後は実保存の判断に従い、推測で古い権限を再採用しない。
- projectの新digestは自動承認しない。承認file/disabled stateをconfig編集と一括更新しない。既存の同内容/digestへの保存済み判断はそのまま通常規則で適用し、恒久的取り消しは明示revokeを使う。他root/idはisolateしない。

## Host / 有界結果
- OperationへRegistrationRead/RegistrationEditを追加。Readはqueue8の所有下で実IO完了/monitorを扱うがjournalへ登録しない。ReadはLogと同じくpublishしない。Editは受理直前に通常の現在domainを確認する。
- journalは既存32件/確定後5分/同session verifier/進行中evict禁止を共有する。DescriptorをControl(Change)とRegistration{kind,target,id,may_stop_run}の有界enumに分ける。Entry/raw文書を32件保持しない。Registrationのdescriptorは1KiB以内。
- Record envelopeは既存`operation_id/write_id/key/digest/change/status/changed/error/effect/cleanup_incomplete`。Controlのwireは完全に現在のまま。Registrationのkeyはserver生成のregistration:user:<id>またはregistration:project:<workspaceUUID>:<id>、digestは確認したSourceVersion、changeはkind=registration_add/replace/removeとtarget/id/may_stop_runだけ。
- queue permit→journal reserve→sendにawaitを挟まない。Starting異常はuncertain/unknown、既存ticketの完了時刻/resultはobserverを増やさず利用する。Core拒否とIO内で判明した競合のfailed/effect noneを区別する。
- 既存operation読取はControlだけ、新registration operation読取はRegistrationだけを返す。異なるdomain/別session/未知/期限切れは404で、未実行の証拠にしない。HTTP切断後もknown UUIDのreadだけで確認し、自動replayしない。

## HTTP契約
新namespace `/api/v1/extension-registrations`。通常のCookie/Host/Origin/query拒否/no-storeを使う。
- POST `/read`: `{target:{scope:"user"}}`または`{target:{scope:"project",workspace_id:UUID}}`。
- ready応答: `{target,root,path,status:"ready",exists:boolean,version:hex64,document:{schema_version:1,extensions:[...]},problem:null}`。正常missingもready/exists=falseの現在空文書。rootはuserでnull、pathは表示用だけ。
- file診断応答: 同じenvelopeでstatus=invalid/unreadable/unsafe、exists/version/documentはnull、problemは固定code。認証/selector/不明workspace/root未解決等は通常の401/400/404/503。
- POST `/edit`: `{operation_id:UUID,target,version:hex64,edit:{kind:"add"|"replace",id,entry}}`または`{operation_id,target,version,edit:{kind:"remove",id}}`。実Soda-Connection-Id必須。id/Entry一致とscopeを検査、任意path/root/unknown field/重複key/tagを拒否。返値はRegistration record。
- POST `/operation`: `{operation_id:UUID}`で同sessionのRegistration recordを読むだけ。
- 共通8KiB/5秒/handler10秒を維持し、明示したPOST `/edit`だけ入力128KiBとする。大入力経路もHost/Originと通常認証・実connection headerを確認し、未認証の大入力を無条件蓄積しない。Entryは64KiB、文書出力64KiB、depth/nodes制限は既存modelのまま。
- `/edit`のraw JSONはnativeの重複key/孤立surrogate/非有限数/depth/node/byteを検査してからtyped wrapperへ渡す。nested Entryをserde_json::Valueだけで受けて重複を見逃さない。
- response上限はread128KiB、record16KiB。新しいVue clientは後続leaf。既存candidate/catalog/controls operationのstrict shapeや既定64KiB readerは変更しない。

## エラー / 終了
未知/不正versionのsourceやunsafe/symlink/読込不能は保存しない。preflightに成功してもcommit前に変わったらcondition failure。empty初期directory以外のtemporary cleanupは現在persistのexact identity規則で行い、cleanup_incompleteを落とさない。accepted writeとread workerは停止時にcore/Hostのdrainが所有し、実IOが未完ならstate leaseを解放しない。全体10秒の未完了はShutdownIncompleteで、独立回収は継続する。

## 受け入れ基準との対応
- AC1: 隔離user/project file・.soda missing・current不正fixtureをreadへ入力し、target/保存先/version/readyまたは診断を確認。readでfile/dir/実peer runを変えない。
- AC2: 実Rust/Node Entryと同文書の別Entryを入力にadd/replace/remove、通常restartで内容を検証。01-storeの実fileと02-apiの実peerを親で結ぶ。
- AC3: version取得後のmanual変更/他writer/重複ID/削除/identity・permission/symlink差替えを入力に保存拒否/元bytes保持を確認。CreateOnlyのcheck後file出現も実OS renameで確認。
- AC4: 実project root2件・承認/新digest/削除を入力に対象だけ失効/回収、他root/run不変、file失敗時と再読込の診断を確認する。
- AC5: 既存登録modelのUnicode/args/views/scope/current不正/全体上限とHTTP nested重複keyを入力にpure/store/HTTPの拒否を検証。parser/readでは実行しない。
- AC6: 実認証session/WS grantと別session/偽/closed/失効、不正Host/Origin/body selector/128KiB超を入力に拒否。read/editに任意path/rootを指定できない。
- AC7: cooperative lockで保留した実IO、HTTP receiver drop/画面close/server shutdown/IO失敗を入力にknown-ID照会、lease、file effect/cleanup/保持と重複を検証。
- AC8: 子01のprimitive/model/store、子02のcontroller/実HTTP/peerを親で結合。既存管理API/Vueの関連回帰、committed独立target外部smokeとfresh finalを通す。受入のskip/正式性能/他OS等の穴を明記しT7全体を完了にしない。
