# 構造設計: 拡張設定と承認

## アーキテクチャ概要
schemaと承認判断は純粋なextension-host、OS/保存の所有はpersist。processはこのworkから呼ばない。future hostだけが起動直前に再読込して両者を結び付ける。共通persistは独立して検証/着地できるため別workにし、ここでは公開契約を要求する。全体Rust-migration architectureのprotocol/domain/persist/hostという依存方向を維持する。

```mermaid
flowchart LR
  host[future host] --> store[extension-host store / root]
  store --> model[config / approval / state models]
  model --> json[protocol RawJson / UTF16]
  store --> persist[persist read / atomic / lock / operation]
  persist --> fs[isolated OS files]
  host -. 起動前の再確認後だけ .-> process[既存 process spawn_limited]
```

## コンポーネント / モジュール
- protocol/raw_json: borrowed syntaxとarray/object訪問、UTF16 quote。設定のschema/root/権限を知らない。
- extension-host/config/{mod,fields,schema,unicode}.rs: bounded field view、first issue、entry/view定義、禁止range。raw field mapはlast-wins/JS列挙順を保持し値は借用。未使用subtreeを構造化しない。schema通過時だけValidatedEntryを作る。
- extension-host/approval.rs: 固定JSON fingerprint、instance key、typed approval read/lookup/list/変更計算/ISO trim。OS IOをしない。
- extension-host/state.rs: ordered disabled keyとset変更計算/上限。OS IOをしない。approvalと異なるfuture扱いを保つ。
- extension-host/store/{mod,config,approval,state,root}.rs: domain problem変換、安全IOのpolicy、root discovery、同一instance busyとsession単一writerの前提。file read/changeをpersist operation内で行う。signatureとpending writeの状態を上位へ返す。
- 別workのcrates/persist: Linuxでnofollow/nonblock/same-fd bounded read、atomic0600 temp/rename、lock lease/identity/stale、bounded worker poolとoperation commit/cancel。domain schema/approval/digestを知らない。未知OSは明示Unsupported。公開契約と試験結果をここへ戻してからstoreを実装する。
- tests/fixtures: pure oracle、metadata/実filesystem、domain storeの同時更新/取消/互換データ、release config_smoke。一時dir以外を書かない。

## インターフェース / データモデル
pure APIはdesignのValidatedEntry/ConfigLoad/ApprovalSet/StateLoad/Digestを正典とする。RawJson field viewのkeyはUTF16、値は元textを借用し、strict unknown keyの診断はsafe ASCII nameだけ表示する。Entry/ApprovalEntry/disabled keyでUTF16を保持し、OS path化時だけstrict Stringへ変換する。Entry/Viewの内容はtypedにし、serde Valueの再帰treeや単なる未検証raw blobを権限判定へ使わない。

persistへの最小契約:
1. OperationPool（上限2worker）: 同じpermitを実worker完了まで保持。futureのtimeout/dropはworkerを追加する口にしない。panicも固定errorへ回収し、busy/permit/lock/tempをcleanupする。
2. OperationContext: ensure_live/cancel/commit。prepareで期限/取消が成立すれば新たな更新を始めない。最終commit権の取得はCASで一度だけ、commit closureにawaitを挟まない。commit前にlock leaseを検査する。
3. Outcome<T>: Finished(Result<T>)/TimedOut/Cancelled/CommitInProgress(PendingWrite<T>)。PendingWriteで最終resultを追える。storeはpending completionを追跡し、writerが終わるまで次writeをBusyにする。呼出futureをdropした場合もPreparingなら取消を試み、Committingなら中断成功と主張しない。
4. BoundedFile/Metadata: absolute pathをopenし、同fd metadataと有限readを行う。owner/mode/limit policyを指定。projectの祖先/.sodaの追加確認とdecode/parseの意味はstore側。
5. AtomicFile: 自分のprivate tempだけを所有し、final renameをcontext.commit内で実行。作成時0600、同parentでrename。キャンセル/失敗は自分のtempだけをcleanup。parentの置換/lock喪失はcommit前に確認する。
6. LockLease: wx0600/random mark、bounded readでmark+identity再確認、自分のままのlockだけ解放。stale比較を2回行い、違うownerや別inodeを削除しない。timeout2s/retry50ms/stale30sはdomain storeの既定値。

## 処理フロー / 状態

```mermaid
stateDiagram-v2
  [*] --> Preparing
  Preparing --> Cancelled: cancel / deadline がcommit権より先
  Preparing --> Committing: commit権CAS + lock確認
  Cancelled --> Done: workerが戻りcleanup
  Committing --> Done: rename成功または失敗 + cleanup
  Committing --> Committing: 待機期限でInProgressを返し完了を追う
  Done --> [*]
```

承認変更: Busy確保→operation permit→lease取得→最新record読込→unreadable/future拒否→対象だけ変更→上限/ISO trim→private temp準備→live/lease/parent再確認→commit権→rename→結果→cleanup→Busy解放。prepare中timeout後にread/write準備が戻っても新しいrenameは始めない。すでにcommit権が取られた場合は取消済みとは返さず、InProgressを上位が追う。状態保存の単一writer仮定は外部のsession ownershipへ依存し、将来host接続時に実証する。

起動側は本work対象外だが、契約として「root/設定/digest/承認/disabledを起動直前に確認、未確定write中は新規起動を見送り、取消対象runは隔離/停止」を必須とする。ここで古い承認cacheを起動許可として渡すAPIは作らない。

## 設計判断 / 未検証
- JSON grammarはRawValueへ委譲し、schemaの有限な深さだけ歩く。未知deep fieldでstack/treeを増やさない。
- Unicode rangeを原典Node17に固定、暗号はsha2/getrandomの既存実装を使う。Nodeをbackendのschema/hash実行に呼ばない。
- arbitrary legacy atのICU照合順は同等と主張せず、256超の自動間引きで原典のUTF16 maxが選んだstampが非ISOならD3により保持/明示拒否。比較に使われない片側atが非ISOでも、選択stampが全て固定ISOなら通常通り比較する。ISO時刻と有効な従来ファイルの通常操作を実証する。
- F11の遅延write windowはcommit/cancelの所有を下位で分離することで閉じる。開始済syscallを後から取消すこと、OS hard realtimeの2s上限を保証するとは言わない。
- 共通persistのAPI名/型は別workで最終確定する。変更があればこのworkのdesign/architectureへ決定記録を追加してからstoreを実装する。別workでschemaを重複させない。

## tasksへの申し送り
pure protocol/Unicode→config/schema/digest/modelを直列でlocal commit。その後共通persistを別workで検証/deliverし、ここへ戻ってfile/root→approval/state store→release smoke/docs→全体検証。T3以降へ入る前に別workのdeliver/公開契約/試験結果をrootが確認し、aidev記録へ参照を残す。file/processを動かすtaskは独立taskcheck、fixture/docsはcross/finalへ集約。最後のreviewは必ず別context。現在workの全体ACや親T4を先にチェックしない。
