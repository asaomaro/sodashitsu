# 仕様: 安全な有限ファイルIOとcommit取消

## 概要 / 設計方針
共通persist crateを追加し、OS handleをblocking worker内へ閉じ込める。OperationPoolは最大2のtry-acquireで内部待ちqueueを作らず、timeout/drop後も実closureが戻るまでslotを保持する。domain JSON/承認は知らない。最終renameの権利と取消をCASで一意にし、確定中はPendingWriteで結果を追う。

## 対象 / feature
crates/persist/src/{lib,error,operation,file,atomic,lock}.rsと必要なlinux内部module、unit/integration tests、release persistence_smoke、workspace Cargo/lock、smoke/docs。default=[]、runtime=[optional Tokio1.54.1 rt/macros/sync/time]、io=[runtime,getrandom0.4.3,nix0.31.3 fs/user on Linux]。Windows/macOSのIO入口はUnsupported。新runtimeプロセスやJS engineは追加しない。

## 依拠する既存の事実
research F1–F8/A1–A5。原典read/atomic/lockとatomicTimeoutProbeはconfig-approval research/fixtureに出所hash。nix openat/renameat/unlinkat/Flockのsafe owned API、Tokio blockingのabort不可はpinned local source。Linux fd/rename/flock/fsyncの一次URLもresearchへ記録。NOFOLLOWやflockをancestor全体/非協調peerのsandboxとは扱わない。

## 公開API / データモデル
- Error: 固定Kind/Stage、optional raw errno、TargetEffect(None/Unknown/Replaced)。元のio::Error本文/pathを保持しない。Debugも入力/nonceを出さない。Noneは対象fileのcommitなしを意味し、準備用directory作成/cleanupやread済みでないことを保証する値ではない。
- OperationPool::new()（2slot）、with_limit(1..=2)、start(timeout,F)->Result<Operation<T>>。T:Send+'static、F:FnOnce(&Context)->Result<T>+Send+'static。time有効のTokio runtimeが前提。runtime無し/容量超過/不正timeoutを固定errorで拒否。cloneは同じpoolを共有し、hostは全storeへ1poolを渡す。
- Operation::cancellation()->Cancellation（clone可）、wait(self)->Outcome<T>。OutcomeはFinished(Result<T>)/TimedOut(Cancellation)/Cancelled(Cancellation)/CommitInProgress(PendingWrite<T>)。PendingWrite::waitで最終result。Cancellation::cancel()->CancelDecision{Cancelled,AlreadyCancelled,CommitInProgress,Finished}、settled()でcleanupを含むworker完了と最終TargetEffect/cleanup失敗を確認できる。timeout前の明示cancelもworker応答を待たず返し、slotは保持する。
- Contextは構築/Cloneを公開せず、!Send/!Syncのthread-bound型。ensure_live()/wait(retry)はworker用。最終commitのCASはcrate内だけでAtomicへ公開。File/Parent/PreparedWrite/LockLeaseもContextを借用するlifetime付き!Send/!Syncで、T経由や別threadへhandleを逃がさない。
- WriterGate::new()/start(&pool,timeout,F)/is_busy()。instance単一write用guardをworkerへ移し、完了/途中panic/queue取り消しまでbusyを保持する。pool満杯とwriter busyを別kindにする。
- file::Metadataはdevice/inode/type/uid/mode/len/mtime/ctime。Identityはdevice/inode。ReadPolicyはmax_bytes/optional expected_uid/forbidden_mode、private(max)は現在uid/mode022を指定。limit+1 overflowを拒否する。metadata/canonicalizeはContextを要求する有限worker用入口。
- BoundedFile::open(ctx,absolute_path,policy) / open_at(ctx,parent,name,policy)、metadata()、read(self,ctx)->Result<Vec<u8>>。open後の同fd stat/owner/mode/size検査、readは上限+1まで。短読みに対応し、try_reserveと小bufferで不用意な全上限先取をしない。途中のreadごとliveを確認する。
- ParentDir::open(ctx,path)/create_private(ctx,path)、path()、identity()、verify_current(ctx)。absoluteなdirectoryをcanonicalize/pinし、現在uid/通常directory/group-other write不可を要求。createは新規dir0700（既存をchmodしない）。logical pathが引き続き同じcanonical directory identityを指すか確認する。
- PreparedWrite::prepare(ctx,&parent,target_basename,bytes)->Result<Self>、commit(self,ctx,Option<&LockLease>)->Result<AtomicReport>。AtomicReportはreplaced/cleanup結果。targetは単一Normal basenameのみ。private temp directory0700/file0600（create時はumaskによる狭いmode可、fileはfd chmodで0600へ）を同parentへ作り、write完了後だけcommit可能。temp identityを保持し、自分のentryだけcleanupする。
- LockLease::acquire(ctx,&parent,target_basename,LockOptions)->Result<Self>、verify(ctx)/release(self)。lock名はtarget+'.lock'。options既定retry50ms/stale30s、markはpid:random128bit hex、最大128byteで読む。advisory exclusive nonblocking flockをlease中保持する。atomicへ渡すleaseは同parent identity/targetに限る。

## operationの順序 / 結果
内部状態はPreparing/Cancelled/TimedOut/Committing/Done。cancelとcommitはPreparingからのCASで片方だけ成立する。cancelはcondvar/watchを起こし、workerのretryを短く終了させる。workerはprepare/read中にdeadlineも確認する。commit権後はdeadlineを取消成功へ変換せず、待機期限ならCommitInProgressを返す。Contextへ渡すdeadlineはworkerのstd monotonic時間とasync待機のTokio時間の両方を起動時に固定する。

結果channel/dropと独立したworker resource guardがslot/phase完了を管理する。開始前にTokioがblocking closureを破棄してもguardでslot/busy/settledを解放する。closure本体をcatch_unwindし固定WorkerPanicへ変換する。自前panic文には入力を含めず、global panic hookは書き換えない。FS guard/WriterGateをdropしてからslot/Doneを解放し、最後にresultを送る。Cancelledでreceiverをdropしてもworkerはliveを確認してtarget renameを拒否しcleanupする。

TargetEffectはrename直前Unknown、成功直後Replacedへ。workerの後続error/panicでもeffectをNoneへ落とさずerrorへ併記する。commit権取得後でもparent/lease検査でrename前に失敗すればNone。1 operationのvisible commitは1回だけで、二度目は拒否。read-only closureはeffect Noneのまま。

## ファイル / atomic / lock
readのNOFOLLOWは最後のfileに対する検査で、project ancestor policyは上位storeの責任。open_atはpinしたparentの相対名へ限定し、File/Parentはworker外へ渡さない。低level metadataはread-onlyだが停止済みcontextで新たなIOを始めない。

Atomicはprivate tempをcreate-newし、同fdへwrite_all→fd chmod0600、temp/file/parent identityを保持する。commitでparentが現在も同じ場所/identityか、temp/fileが自分のままか、leaseが対応して現在も所有中か確認し、最終renameatを行う。tempは新しい別inodeへ置換されていれば削除しない。rename後のcleanupも自分の既知のtempだけを対象とし、再帰deleteしない。targetをcleanupで消す経路は作らない。失敗時のcleanup失敗はreport/制約に残し、無条件で完了扱いにしない。

親を新規createした場合、cancel後に空の準備directoryが残り得る。元からあるparentを勝手にchmod/removeしない。取消成功はtarget commitを開始しないことを保証する。開始済みmkdir/read等やmetadata side effectまで戻すと主張しない。

Lockはcreate-new→fd mode/regular/uid→flock→bounded mark write。自分のmarkとdevice/inodeを確かめ、release時も現在pathが同じinode/markならunlinkする。stale候補はbounded/no-follow/regular/ownerを確認し、nonblocking flock取得後にage/mtime/ctime/inode/contentを二重確認、現在pathも同じならだけ削除する。活動中Rust leaseのflockを期限だけで破らない。旧Nodeはflockを使わないため、古いpeerがstale lockを削除する全競合は検証対象外として記録し、初回切替の計画停止/同時writerの整理へ引き継ぐ。非協調same-UID attacker/root/network FSの完全防御ではない。

## 永続化 / 異常系 / 限界
原典と同じatomic replace、fsync無し。電源断時のdurabilityは追加保証しない。network filesystemのrename resultやflockの意味は未検証で、commit IO errorはUnknownとして再読込が必要。明示Unsupported OS/lock未対応FS/owner/mode不適合を成功扱いにしない。

writerは新しいstate bytesの上限/shapeをdomain側で確認する。common層はJSONや承認を知らない。上位hostはCancelled/TimedOutをtarget commitなしと扱えるが、InProgress/Unknown/Replaced errorは結果/最新fileを確認し、未確定結果を起動許可にしない。worker全2件がFSで停止していれば新workはPoolFull。runtime shutdownの有限性やsyscallを強制中断できるとは言わない。

## 受け入れ基準との対応 / 入力
- AC1: F1/F2/F3のsame-fd手順を入力に、実fileのsymlink/directory/FIFO/mode/owner/sizeと、注入ShortReader/growing source、path差し替え後のfd保持、UTF8等はdomainへ返すraw bytesを検証。
- AC2: F5を入力に、gateで止めたworkerにtimeout/cancel/dropし、slot2/WriterBusyを保持、gate解除後に解放する。開始前closure破棄とpanicも固定outcomeへ。Context/handleの!Send性はcompile-fail doctest等で確認する。
- AC3: F1 atomicTimeoutProbeとF4を入力に、prepare gate→取消→解除でrenameしないこと、commit gate→期限→InProgress→成功/失敗の最終result、置換前は旧file/後は完全なnew bytes、file0600、target identity/cleanup/effectを検証する。回帰はfixだけrevertして実失敗を保存する。
- AC4: F6/F7を入力に実2peer/実processの競合、active flock/stale/mark/identity差替、途中失敗/取消のrelease、他lock/tempが残ることを確認。coop Rust/local Linuxの範囲を超えた保証をしない。
- AC5: 一時dir内だけのrelease persistence_smoke（read→atomic→lock→cancel/pending outcomeのusable state）、既存全smoke、workspace checks/build/外部worktree、taskcheck/cross/final review。public契約と制約をconfig-approval T4へ戻し、途中pushせず継続。

## 複雑度
新しいblocking owner/outcome/FS resource境界があるためarchitecture工程を実施する。operation→file→atomic→lock連結の直列taskに分ける。
