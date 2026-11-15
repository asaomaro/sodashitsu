# 構造設計: 登録編集の保存producerと認可API

## アーキテクチャ概要
親の要件/designに対して01-storeが現在文書の安全な保存を提供し、02-apiが実画面の認可/target/結果へ結線する。01だけでは認可されたHTTPから保存する製品機能が完成しない。親の結合試験で双方を受け入れ、Vueの編集フォームは別leafへ残す。

```mermaid
flowchart TD
 HTTP[02 認証HTTP / 新namespace] --> Host[02 Host queue / grant再検査]
 Host --> Registry[02 Registry target binding + 単一write予約]
 Registry --> Store[01 ConfigEditStore / current Document plan]
 Store --> Pool[既存 pool + WriterGate + WriteOperation]
 Pool --> FS[01 stable read / pinned child / guarded atomic]
 Registry --> Tracker[既存 WriteTicket tracker / completed_at]
 Pool --> Tracker
 Tracker --> Journal[02 bounded Descriptor journal]
 Journal --> HTTP
 Domain[既存domain watch] --> Registry
```

## コンポーネント / モジュール
- `registration/Document`: pure current edit plan。Entry以外のwire schema/IO/認証を持たない。
- `store/edit`: trusted ConfigLocation、opaque SourceVersion、stable inspection、current文書のmergeとcooperative mutation。poolを借り、private path/identityとtemporaryをIO workerが所有する。HTTP依存を持たない。
- `persist/file`・`atomic`: pinned child初期化、同FDのstable read、commit直前のcheck、CreateOnly。JSON/Entry/画面/承認を知らない。新機能も同Context/leaseで操作し、cancelledでもtemporaryのexact ownership cleanupを妨げない。
- `controller/edit`（新規）・model/actions/reconcile: userまたは既知workspaceのrootからlocationを確定し、screen/operations permit/Registry bindingと単一writeを検査する。既存trackerとisolate/reconcileの所有を継承。FSへbodyのpathを流さない。
- `runtime/registrations`（必要なら新規）とHost: HTTP型/固定codeとcontroller値の変換、accepted jobをqueueへ所有。readはdirty/publishを起こさず、editは現在domainとgrantを再検査してcoreへ入る。
- `extensions/journal`: ControlとRegistrationのbounded Descriptor、same-session結果。IO/追加observerを所有せず、既存ticket.progress/completed_atを読む。両domainで32件を共有し、結果endpointでdomainを照合する。
- 根拠: design各節の新責務定義、research F1–F15/A1–A6。既存低層/現在型/所有と、追加後の構造を区別する。

## 子間契約 / データモデル
01-storeの凍結契約:
- `RegistrationEdit` Add/Replace/Removeとimmutable `Document::plan_edit(scope, edit)`。
- trusted Rust `ConfigLocation` User/Project、public accessorだけの`ConfigSnapshot {document,exists,version}`、固定のconfig/entry StoreError。SourceVersionはopaque64hex、pathやraw bytesをDebugに出さない。
- `ConfigEditStore::inspect(location)`はpool Operationのbounded read、`edit(location,version,edit)`は既存WriteOperation。新しい独立task/actorを増やさない。
- readは永続変更なし。writeはcooperative lock/current version/plan/prepare/最終check/conditional rename。SourceVersionのparentは自分のlock/tempで変わるmtime/ctimeを含めない。初期child作成を自分の変更として扱う条件はdesign通り。
- storeのWriteReportはconfig fileのchanged。directory初期化が残る場合、file effect noneと「何も作られなかった」を混同しない。WriteOperationのeffect/cleanup/commit-in-progressを既存trackerへ渡す。

02-apiの凍結契約:
- selector `{scope:"user"}`または`{scope:"project",workspace_id:UUID}`をRegistryの一つのlockでbound targetへ変換する。Root未解決をpath推測で救済しない。
- inspect→ready/invalid/unreadable/unsafeの固定HTTP envelope（design）。新write requestはoperation_id/target/version/editで、raw128KiBのnative JSON検査後にcurrent Entryへ変換する。
- coreのwrite startは現在targetと同epoch/画面を検査し、受理したIOはそのtargetを保持。workspaceの後の移動で別rootへretargetしない。
- Registration descriptorは1KiB以内、Entry/全JSONを保持しない。旧Controlのwireは不変。新read/edit/operation namespaceを用い、既存Vue validatorを緩めない。

## 処理フロー / 所有
1. HTTPはHost/Origin/auth、明示大入力経路は実connection headerも検査し、bounded body/current JSON/selector/Entry/versionを検査。
2. Hostはqueue permit後journal枠を予約し、await無しでRegistrationEdit jobを送る。body/Entryは最大8jobのqueueへ移す。
3. journalを予約した後のgrant/target/単一write等の既知の拒否は、Host ownerが同じrecordをrejected/effect noneへ確定し、terminal保持/evict規則へ渡す。予約をqueuedのまま放置しない。core呼出し直前はStartingへ移し、ticket取得後だけtrackerを参照する。Starting異常は既存guardがuncertain/unknown、未開始queuedの停止はclosed rejectionとして所有する。
4. ownerは同session grantを再検査。Registryがtarget binding/単一writeを確認してConfigEditStoreのIOを開始し、既存trackerがWriteTicketを所有する。Replace/Removeの対象だけを必要に応じisolateする。
5. workerはpinned sourceのcooperative lockとversionを確認、current Documentをplan、private temporaryをprepare。commit直前にsourceを再検査する。missingはCreateOnly、既存はReplace。異常時は元fileと未知のentriesを削除しない。
6. trackerは結果/settlement、予約・pending解除、completed_at、final publishの順で所有し、実保存からreconcileする。journalは既知UUIDで状態だけ返す。
7. caller disconnect/session更新はaccepted IOの取消成功を意味しない。server stopは既存stop_cut/drainでIO実完了までleaseを保持し、10秒未完は正直に報告して独立回収を続ける。

readのフローはHost queue→bound target→store.inspect→bounded response。画面の表示だけでpublish/reloadやfile/dir作成を起こさない。必要なdomain更新は既存watchが所有する。

## 設計判断
- 一つの大きな保存/controller/HTTP変更より、producer値とIO意味を先に検証する2subtaskを採る。両方の共同受入が製品要件のため、子のreviewだけで親を完了にしない。
- 新規の汎用filesystem editorや任意callback RPC、無制限Value journal、Entry/認証secretの履歴保管を作らない。
- stable snapshotとcooperative lease/直前checkは現在のmanual変更を検出する。同OSユーザーの非協調renameを既存fileで原子的CASとして防ぐという主張はしない。CreateOnlyだけは実OSのno-replaceを使う。
- source invalid/unsafeは修復しない。既存projectの承認可能なgroup-writeと、編集可能なpermissionを同一視しない。旧形式reader/変換を挟まない。

## tasksへの申し送り
- 親tasksで01-store→02-apiの境界を確定し、子にはtasks/coding/test/reviewだけを作る。各taskはroot実装、重要taskcheck、local commit。並行実装しない。
- 01はpure model、pinned child/stable read/guarded commit、storeの実IOとcurrent固定error consumerのcompile整合まで。02はtarget/authority/write/journal/HTTP/実peerまで。機能の未結合は子test-resultへ残し、親で閉じる。
- 子単体smokeはその成果物へ限定した終了commandをaidev smokeで実行し、scope/生出力/一時configのexact復元を記録する。全体18本と既存Vue40browserは親のcommitted外部worktreeで実行し、理由なく全体を二重に実行しない。新保存試験は既存--extensions/--config等の適切な入口へ結線して恒久化する。
- 修正の負対照はactual file/HTTP・再build・source厳密復元。副作用や所有のtestを単純な実装mirrorで代替しない。
- 各子の差分crossと独立review、親の契約結合testと新規context全体finalを省かない。親T7やVue editor/package/serviceは別の未完了scopeとして残す。
