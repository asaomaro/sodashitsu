# 構造設計: PJファイルの有限IO・保存ticket・画面

## アーキテクチャ概要
requirements/designの12ACを、operation-bound filesystem producer、actual current service、served Vue consumerへ分ける。値とFSは認証を持たず、scope/document UUIDは権限を持つbearerではない。最終の作用権限はactual CallerGrantとSourceの現在PJ epochが持つ。designのHTTP/DTO/limitsが正典。

```mermaid
flowchart LR
 A[Vue modal / current workspace] --> H[HTTP auth / bounded body]
 H --> B[Files Broker / scope + document journal]
 B --> G[Actual caller + Source PJ epoch]
 B --> Q[Owned queue8 / active2 / write1]
 Q --> P[Persist OperationPool / Context]
 P --> F[Workspace Files Core / pinned parents]
 F --> R[Stable read / descriptor list / bounded search]
 F --> W[PreparedWrite / hash + current commit]
 W --> S[rename / actual effect + cleanup]
 S --> B
 B --> O[known ID status / no replay]
```

## コンポーネント / モジュール
- `crates/persist/src/file.rs`（必要ならprivate directory moduleへ局所分割）: Metadata.links、明示DirectoryPolicy、ParentDir.open_with_policyとchild/current検査への継承、bounded descriptor names。既存private open/ReadPolicyの意味と0600既定は不変更。trusted literal `.` のopenatでCLOEXEC OwnedFdを安全に作り`nix::dir::Dir::from_fd`へ渡す。F_DUPFD raw→OwnedFdの新unsafe変換は使わない。Contextを借用する型はthread外へ出さず、raw descriptorをpublicへ渡さない。
- `crates/persist/src/atomic.rs`: 既存prepareをprivate0600に保ち、明示mode0777のprepare入口だけ追加する。modeはtemporary内のdataにだけ適用し、parentはchmodしない。new APIの呼出側がowned/singlelink/no specialbitsを検査する。Context commit/effect/cleanupの既存規則は変えない。
- 新`crates/workspace-files`: `values/requests/status/limits`はstrictcurrent ID/path/query/version/DTO、`project/read/list/search/write`はContextを受ける同期filesystem処理。依存はpersist io、protocol boundedJSON、serde/sha2/uuid等の既存workspace依存。server/Authority/HTTP/Vueに依存しない。Core Errorは固定enum。公開ReadTicketはpath/rootidentity/Metadata/hash/writableの信頼済み値で、Deserialize不可・text/FDを持たない。読込結果はticketとtextに分け、textや内部pathをDebugへ出さない。
- `runtime/panes/source/workspaces.rs`（新private module）: project stringとepochのmapをdocument/instancesと同じpublicationで計算する。PJ-only epochとcurrent documentを一回のreadで取得するAPIをSourceへ追加する。通常publicationのgate/busy分類と既存instanceepochは維持する。
- `runtime/caller.rs`（新private module）: 現apps/grantsのCallerGrantをprivate共通化するだけ。auth/session verifier/Clients/check/current接続の意味は変えない。apps側に再実装や公認でないconstructorを増やさない。
- `runtime/files/{mod,scope,records,owner,write}.rs`（新）: actual CallerGrant/Source/StateFiles/Clientsを依存注入し、有限scope/doc/journalとowned jobの受付/結果反映を所有する。scopeはconfigured/canonical rootとidentity/PJepoch/owner/expiry、documentはReadTicket/元scope/owner/expiryとwrite phase/effect/cleanup/fixederrorだけ。新readがsearch内部でticketを作ることはない。scope/ticket/resultはvolatileで通常restartへ保存しない。
- `runtime/http/files.rs`（新）とhttp router/shared startup/transport shutdown: designの6endpointだけをcurrentAPIに結線。actual認証は巨大body収集前とparse後に検査。same-session GUIは架空に作らず、session callerとして扱う。値/limit/errorはCore共通。Broker停止と実IO待機を既存manager終了へ接続し、shutdownのnamespace leaseを守る。
- `web/src/{files,file-client,file-operations}.ts`（新）: exact DTO/byte bounds、current workspace/scope/local generation、known document一回保存/manualstatusを担当。client fetch/body limitsを流用し、strict parserのbudgetだけ用途別に明示する。静的DTOのshape不一致を成功へ救済しない。
- `web/src/components/WorkspaceFiles.vue`（新）/App.vue/必要CSS: native modal/label/button/list/textarea、dirty破棄確認・競合draft保持・clipboard/key/wheel隔離・focus復帰。PJ変更は既存AppManager.setProjectの保存経路を利用し、新しいPJ設定台帳を作らない。既存display iframe FocusLeaseへmodalを登録しない。
- tests/docs/smoke: primitive/Core、server actual fixture、served DOMを責務別に検証。source不変更suiteの結果を再利用し、rootで一次資料/probeを照合する。子レビューと親全結合を区別する。

## インターフェース / モデル
Core `ProjectSpec`はabsolute configured root＋expected identity、`ReadTicket`はserverが実読込でのみ作る値。Core::read/list/search/saveはContextとProjectSpecを受け、relative parser/root/chainの再検査を一箇所で使う。read ticketのmode/uid/nlink/hash/ctimeをsaveで再照合し、saveは最終current predicateを呼ぶが自分では認可しない。predicateはIO検査の後、Source current guard内でCallerGrantとscope epoch/recordphaseを検査しcommittedへ遷移する。renameはそのguardの外で既存PreparedWriteが所有する。

Brokerのrecordはserver発行UUIDと同session verifierで索引する。保存が未受理のidle文書だけが一度queuedへ進む。同documentへの追加saveはtextを読まず同じStatusを返す（request自体のbounded shapeは検査）。queue予約に失敗した場合はidleを変えない。queued以降は同IDから新保存を作らない。terminal/不在ticketのlookupは作用しない。statusは認証/元ownerだけを検査し、失効したscopeの最終結果も確認できる。未認証/別ownerのID探索には内容を返さない。

ScopeとDoc payloadはbounded map、元textはread HTTP reply/accepted write jobだけが保持する。返却前・commit前にguardを再取得する。guard順はSource→records、actual CallerGrant.checkはscope current callbackでも実行する。guard内は有限値検査/状態遷移/try_sendのみ。IO/await/通知/最後のFDや大きなtext dropは外。Sourceの一時publication競合はbusyにし、失効印を付けない。statusは短いrecord snapshotをコピーしてguard外でencodeする。

## シーケンス / state
```mermaid
sequenceDiagram
 participant V as Vue
 participant B as Broker
 participant O as Owned IO
 participant F as Pinned Core
 participant G as Current Source / Caller
 V->>B: scope + read
 B->>O: bounded job / namespace lease
 O->>F: stable read + metadata/hash
 O->>G: current check after IO
 B-->>V: server document ID + text/version
 V->>V: edit / explicit Save
 V->>B: save(known document,text) once
 B->>G: current / reserve queue / idle to queued
 B-->>V: known Status
 O->>F: reopen / metadata/hash / private temp
 F->>F: final parent + contents verification
 F->>G: current predicate / mark committed
 F->>F: rename + cleanup outside guard
 O->>B: actual result + effect/cleanup
 V->>B: manual status(known document)
 B-->>V: saved / failed / cancelled / unknown
```

```mermaid
stateDiagram-v2
 [*] --> idle: stable read ticket
 idle --> queued: bounded save admission
 queued --> writing: owned worker
 writing --> committed: final current predicate
 committed --> saved: actual replace + cleanup
 queued --> cancelled: precommit stop/expiry
 writing --> cancelled: actual precommit cancellation
 writing --> failed: changed / stale / IO
 committed --> failed: actual error / cleanup with known effect
 committed --> unknown: uncertain actual effect or worker loss
```

committed stateは保存成功ではない。Contextのcommit claimがcurrent predicateより先に行われても、predicateが失効を拒否すればactual effectはnoneのfailedになる。predicate通過後の失効/HTTP caller取消は既存owned commitを失わせない。外部writerの最終検査→rename間raceは完全なCASではないとdesign/docsへ引き継ぐ。保存済み後の次編集には新しいread ticketを使い、旧ID/unknownの自動retryをしない。

## 並行性 / shutdown / deadlines
ownerがqueue8を受け、active jobを最大2つ・writeは最大1つに制限する。write待機中もreadonlyを処理できる有限schedulerにする（private pending queueを増やさずqueue枠を保持）。各accepted jobはreply observerから独立したowner taskとStateFiles leaseを持つ。実blocking closure自身もleaseを持ち、JoinSet/Operation/PendingWrite/monitorをownerが最後まで保持する。pool2はこのprovider専用で他state保存枠を奪わない。

readonly deadlineは受付時点から5秒、queue内も加算、list/searchのsoft cutoff4秒/hard1秒前と最終検査済みpartialだけlimitedを返す。hard deadlineを超えるreadonlyは504固定error、actual IOは後でsettleするまでpermit/FD/lease保持。save10秒はprecommitまで、commit中は期限で実IOを捨てない。失効/stopは未commitに取消intent、accepted nonterminalをTTLで削除しない。shutdown deadline超過はIncompleteとし、owned inner cleanupを継続する。

## 設計判断
既存private設定を緩める方法ではなく明示project policyを追加する（F1実probe）。read hashだけの一般writeを際限なく再受付せず、server-known読込ticketを一度消費することでlost reply/receipt expiryの再起動を防ぐ。textやFDをticketへ長期保存せず、再openとmetadata/hash照合でroot/file変化を拒否する。UIはまずnative modalで日常操作を成立させ、T13の全UI整理/Git/remote機能は未完了として続ける。

## tasksへの申し送り / 分割境界
01-core: persist局所拡張とpure DTO/Context FS/read/list/search/saveのproducer。02-runtime: 実Source PJepoch/CallerGrant共通化/Broker/journal/owned scheduling/actual認証HTTP/起動終了。03-ui: typed clientとminimal native modal/実server DOM/恒久smoke/docs。子の単独test/review後、親で全結合test/cross/fresh final/local deliver。多段splitや子deliver無し。doc/testだけはcross、保存/権限/所有/shape/状態taskはtaskcheck。rootが実装/一次sourceを行い、別contextは点検だけ。各task local commit、途中push無し、全体scope/上位未完了を維持する。
