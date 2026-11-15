# 構造設計: 拡張の画面管理

## アーキテクチャ概要
```mermaid
flowchart LR
  UI[ExtensionManager / native dialog] --> C[Client / bounded typed HTTP]
  C -->|Cookie + live connection UUID| HTTP[HTTP admission]
  HTTP -->|queue slot + journal reserve| Owner[Host owner]
  Owner -->|grant再検査 / expected digest| Core[Controller actions]
  Core --> Tracker[既存独立write tracker / completed_at]
  HTTP -->|同sessionのreadのみ| Journal[32件operation journal]
  Journal -->|ticket progress / 完了時刻を参照| Tracker
  UI -->|caller既知のoperation UUID| Journal
```

## コンポーネント / モジュール
- `controller/runtime.rs`: 一つのstate lockで一覧metadata、選択1件のDesired候補を返す。現在のViewにid/scope/configured_enabled/disabled_by_user/group_writableを加え、root/全entryは候補だけにする。
- `controller/actions.rs`: set_enabledはexpected Digestを必須とし、key/current digestを同じlockで検査（D7）。WriteTicketへ共有completed_atを追加。既存trackerがIO/settlement/cleanupの結果確定後、最終WriteProgress送信直前にInstantを設定する。新observer taskは作らない（D5）。
- `runtime/lifecycle.rs`: ConnectionGrantのUUID accessorとClientsのcanonical live接続検査。identity/session/cancel/Runningの既存境界を維持する。
- `runtime/extensions.rs`と新規`extensions/control.rs`: 実Clientsを参照するNoServices wrapper Ports、ChangeOperation/候補、既存queue ownerのdequeue grant再検査とcore action接続。Host/workerはSharedを参照せず循環を作らない。
- 新規`extensions/journal.rs`: session verifierに結び付いたbounded request/reservation/record。queued→ticket/rejectedを所有し、ticket.progress/completed_atを読むだけで結果を投影。Core IO/Controller/Filesのownerにならず、参照するticket cloneだけを保持する。
- `runtime/http.rs`: 通常admit/auth、strict bodyとheader、candidate/operation読取、change書込の経路。候補と結果はread-only同期入口から返し、設定publish/queue/保存を起こさない。Logの既存read-only境界も維持する。
- `web/src/extensions.ts`: current型とbounded validation、UI用の結果分類。`Client`は既存connection/epochからheadersを作り、明示read limitとread取消/非再送を提供。
- `ExtensionManager.vue`: 1つのdialogで一覧/詳細/log/確認、直列の観測、operation_idとaccepted送信promise、focus/open generationを所有する。Appは入口とphase/open/blockedを接続し、背面paneへUIキーを漏らさない。
- 根拠: designの既存事実節、research F1–F10/A1–A7。新規の責務・ファイルは本節の定義。

## インターフェース / データモデル
- `ControlChange` = Enabled(bool)/Approve/Deny/Revoke。`ChangeRequest`はoperation UUID/key/expected Digest/change/live ConnectionGrantを持つ。root/entryはcurrent候補から得る。
- `Journal`は最大32Record。各Recordはcaller UUID、owner verifier、key/digest/change、queued/rejected/captured WriteTicket、受理/拒否時刻を持つ。core ticketは最終progressとcompleted_atを共有する。最終結果のcopyを独立taskで追跡しない。
- `OperationRecord`のwireはdesign通り、statusとeffect/cleanup/changedを区別。queued/rejectedはeffect none、running/uncertainは未確定。succeededはFinished(Ok)だけ。エラー分類に元本文/secretを含めない。
- candidate/result/logのreadはmutationではない。Client.httpは既定64KiBを保ち、管理一覧/log2MiB、候補128KiB、operation16KiBとread-only semanticsをprivate呼出で明示する。readは閉鎖時取消可、changeは取消しない。

## 受理 / 結果フロー
1. HTTPでsession/Origin/Host/shape/UUID/digestと実connection grantを検査。
2. Host.callの同期部分がmpscのqueue permitを先に確保し、Changeのみjournalのrecord枠/ID重複を検査してqueued recordを登録、そのpermitでJobを送る。sendまでawaitを挟まない。枠や重複に失敗した場合はpermitを解放し、書込intentを受理しない。
3. ownerは通常authとChangeのgrantをdequeue時再検査し、同grant IDでcore actionを呼ぶ。現在snapshotをpublishするのは明示管理だけ。core候補/結果/logの観測ではdirtyを立てない。core rejectionもqueued recordへ記録する。
4. core ticket取得後、journalにticketをattachして応答を作る。HTTP replyのreceiverが消えてもrecord/core trackerは存続。callerは送信前から知るoperation UUIDで後からreadできる。
5. read時はticket.progressとcompleted_atから結果を投影する。StoreError/Settlementのeffect/cleanupを保存された分類として返す。terminalの保持期限はcore completed_atまたはrejection時刻から5分。満杯時は古いterminalをevict、進行中を削除しない。重複拒否は保持期間内だけ（D6）。
6. UIは受理前Busyと、記録された受理後rejection/実保存結果を区別する。結果不明や404は未実行と推測せず、mutationを自動再送しない。current状態を読み、新しい明示intentだけが新UUIDを使う。

## 終了 / 失効 / 取消
- UI closeはreadとtimerだけ取消し、既知operation UUID/送信promiseを保持。connection更新後は同sessionの結果readで復旧し、古いgrantの操作を再送しない。logoutはprivate表示を破棄する。
- server停止は新job受付を閉じ、queuedをClosed rejectionにし、既存core stop/WriteTicket取消・settlement・drainで実IO完了までleaseを保持する。journal prune/Dropはcore処理を取消さない。異常owner guardのbundle回収は前leafのまま。
- screen権限は実native画面接続capabilityと通常認証の組合せ。完全user資格情報や同一OS userに対するhuman判定/OS sandboxではない。Node/native NDJSONには管理methodを公開しない。

## UIの構造とfocus
Appの単一入口とphaseを受け、componentは一覧/詳細/確認のstageを持つ。APG/HTMLに従いshowModal/closeを使う。見出し・内部scroll領域と明示buttonへfocusし、dialog自体にtabindexを付けない。stage/selected key/open generation/focus intentでlate応答のretarget/奪取を防ぎ、詳細/確認stageから戻るときに対象buttonが消滅していたら、表示中の管理タイトル等へ戻す。dialog全体を閉じる場合は元のApp入口、消滅時は表示中のAppの別入口へ戻す。logoutでApp自体が消えた場合は新しいlogin画面のfocusを妨げない。queued closeは現在openを検査する。manager openはAppのPaneView blocked/PaneLayout disabledにも反映する。read loopは1本直列で2秒間隔、closeで停止する。

## 設計判断
新しいauth session・固定screen文字列・無制限履歴は不要。coreの既存trackerを所有の中心にし、journalはbounded観測だけとする。全登録本文は選択時だけ取得し、native modalの段階表示でnested focus trapを増やさない。手動user設定の将来変更まで固定する保証と、現在catalogへのdigest受理検査を区別する。

## tasksへの申し送り
core metadata/digest/completion時刻 → live grant/Ports/journal/HTTP → typed Client → 最小Vue/focus → 実Node/Rust/UI統合・文書。状態/権限/保存/プロトコルのtaskは個別taskcheck、test/doc主体はcrossへ。上位scopeと実ソースから20files前後で実装できるかtasksで確認し、30超や独立seamが必要なら分割する。最後のfresh final、修正の負対照/差分再review、外部committed own-target smokeは省かない。
