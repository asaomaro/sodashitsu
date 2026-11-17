# 設計: readonly work inspectionの構造

## アーキテクチャ概要
Coreは有限の固定sourceと実FSを扱い、runtimeが実session/PJの権限とIO所有を扱う。Vueはcurrent APIの結果を現在の画面intentにだけ採用する。新catalogueを既存fileの書込Documentへ登録しない。

```mermaid
flowchart LR
  App[App current Source / PTY isolation] --> UI[WorkInspection native dialog]
  UI --> C[typed client / one owned request]
  C --> H[HTTP work inspect/read]
  H --> W[work Broker / finite records]
  W --> B[FileBroker internal InspectionBinding]
  B --> S[actual CallerGrant / Source PJ epoch]
  W --> O[owned queue / OperationPool / StateFiles lease]
  O --> K[work-inspection Core]
  K --> F[workspace-files project/read/list]
  K --> P[persist literal child / pinned directory]
  K --> Y[bounded YAML metadata]
```

## コンポーネント / モジュール
- `crates/work-inspection/src/{lib,limits,codec,contract,metadata}.rs`: strict DTO/enum/count/UTF-8/field validation、固定error、deserialize-only YAML。UUID/Version/FilePath/Expiryはworkspace-filesのvalidated型を再利用する。wire DTOにはproject root/ReadTicketを入れない。
- `sources.rs`: 起動時trusted home/engine/admin入力と現在PJから候補root/固定rule名を生成する。祖先は16段のnearest `.git` metadata判定、無しはPJだけ。sourceはconfigured anchor ProjectSpec+literal prefixで表し、child sourceを新trusted rootとしてcanonicalizeし直さない。projectの祖先自体はこの固定探索で決めたanchorとしてpinする。
- `catalogue.rs`: Contextに結び付けたbounded list/read、metadata収集、実体dedupe、規約priority、固定診断とlogical byte課金。`Catalogue`は非Deserialize、ProjectSpec/root table/item tableを持つ。本文/FD/書込権限を持たない。SKILL.mdのactual ReadTicketからmetadata/versionを記録する。
- `read.rs`: item IDをtrusted recordへ解決し、PJ/root/親chain/SKILL/versionを前後で検査し実text/hashを返す。規約のpriority guardは同じdirectoryの固定候補の存在/内容版を保持し、overrideの出現・非空化もchangedへ。resourceはskilldirectory内のliteral FilePathのみ。
- `runtime/files/inspection.rs`: narrow internal `InspectionBinding`（非Deserialize、既存Bindingを包む）とcapture/current-check。`Broker::binding/with_binding`を使い、same-runtime auth/status/PJ epochを再利用する。内部current-checkはsmall closureをSource→files recordsの既存順序内で実行できる。work recordsの最終swapもここで行い、既存guardの外で大きな値をdropする。
- `runtime/work/{mod,owner,records}.rs`: actual FileBroker bridge/CallerGrant、clock、configured trusted source、有限catalogue、IO admission/期限/取消/settlement/shutdown。rootのみ実装し、独立contextは点検する。
- `runtime/http/work.rs`: 同じsessionのpreflight、既知POST route/body budget/JSON、fixed errorと有限encode。認証は本文の前、未知path/methodもnamespace境界で処理する。
- `runtime/mod.rs::Shared`/`transport.rs`: mandatory work Brokerの生成と終了join。work shutdown後にFileBroker shutdown、両方の実IO終了後にStateFilesを解放する。途中startup失敗でも生成済ownerが取消とactual leaseを保持する。
- `web/src/work-inspection.ts` / `work-client.ts`: DTO/parser/limited request、latest intentとone actual HTTP owner、current binding/connection epoch、失効時破棄。
- `web/src/components/WorkInspection.vue` / `App.vue`: native modal/plain text、explicit kind/refresh/item/resource/back、focus/IME/PTY境界。既存fileのcontrollerへ機能を混ぜない。
- crate/runtime unit・HTTP/privatefixture、web unit/served browser、恒久smokeとdocs。各層単独の検証と、親のactual FS→API→served Vue結合を区別する。

## インターフェース / データモデル
wireはdesignのInspectRequest/Reply、ReadRequest/ReplyとSource objectだけ。typed getters/constructorsとduplicate-rejecting JSON parserを入口に置く。missing null fieldも拒否、unknown keys/enumは拒否。response検証はitem ID重複、rule/skill ID交差、source role/ancestor条件、diagnostic code/count、path/name/descriptionの上限も見る。

Core `TrustedSources`は起動時に作る固定設定。`inspect(Context, ProjectSpec, Kind, TrustedSources, cutoff)` はfinite `Catalogue` とmetadata DTOを返す。`read(Context, Catalogue, item_id, optional FilePath)`はreadonly text/hash。Core引数は権限ではなく、runtimeだけがactual認証/bindingへ結び付ける。item IDはdomainのOS random UUID生成を使い、失敗時はInternal。wireからticketを復元しない。

runtime recordは `Arc<Record>{id,owner,binding,expires,core_catalogue,logical_bytes}`。小さいArc cloneのみguard内。captured requestは所有者とbinding、one-shot reply、deadline、queue permitを持ち、blocking closureはnamespace leaseを持つ。record返却時の採用closureはcurrent-check→work records lockの順。work lockを持ってFileBroker/Sourceへ逆順に入らない。

CoreがIO後にPJ物理identityを再検査してからworkerを終える。runtimeはactual settlement後、Source/authとcurrent timeを再検査して採用する。IOとSource lockを同時保持せず、physical checkは返却直前の観測を保証する（FS全体の不可能なatomic snapshotは約束しない）。directory/file/version変更を見つけたときの別root再束縛は行わない。

## 処理フロー / 状態遷移
inspect: caller/check→capture binding→finite admission→owned job→pin physical PJ→固定roots/規約→bounded metadata→全使用root/PJ reverify→actual IO settlement→current-check/adopt/encode。閉じたobserverにはrecordを作らない。

read: caller/current-check/owner/TTL→record Arc取得→finite admission→owned job→PJ/root guard→listed SKILL/rule/current priority検査→literal resourceまたは本体stable read→SKILL/rule/root/PJ再検査→settlement→current-check→reply。stale/changedでcatalogueを黙って再作成しない。resource fileの新しい版は毎回actual bytesからhashを作る。

queue4/active1、hard5s/soft4s。pending jobは全体数4のpermit、activeはpoolの実slotを持つ。observer timeoutはIO完了ではない。operation.waitが取消/timeoutでもcancellation.settledを待ってからactiveを外す。revocation/Source/status watchとstop Notifyでpending拒否/active cancel。stopping後はnew admission無し、pending drain、実IO全部join、recordをguard外drop、ownerの終了を保存する。故障時はClients faultと実pool/namespace leaseのcleanup ownershipを残す。

Vue: Closed→Loading catalogue→Catalogue→Loading item→Text。kind/refresh/item/resourceはlatest intentを更新し、old actual requestはsettlementまで所有する。結果採用条件はopen/disposed状態、same connection epoch/workspace/PJ generation/kind/catalogue/item/intent。PJのABAは現在文字列だけでは判断しない。unrelated publicationは保持、対象変更ではStale表示とmanual refresh。current snapshotが変わっても黙って新PJのinspectを送らない。close後はfocus復帰の一回以外非同期focusを行わない。

## 設計判断
新serviceは独立IO poolでcritical state/file writeから分ける。共通認証/Source判定のコピーを避けるためFileBrokerに小さい内部bridgeだけ足す。汎用provider framework/権限基盤への全面refactorは行わない。metadata/bodyを同時に全件保持せず、選択読取に分けて軽量化する。fixed names/pathとchild no-followにより任意host read/alias resolverの追加を避ける。CLI設定/実行時enabled状態は推測しない（D2/D3）。

## tasks への申し送り
大規模高結合なのでCore→actual runtime→Vueの3子へ単層分割し、親統合test/review/local deliverでユーザー価値を受入する。Core単独はauthを、runtime単独はserved DOMを受入済みにしない。各重要protocol/FS/state/IO taskはtaskcheck、test/docsのみはcross。全差分fresh final/修正再review、actual guard負対照とexact復元、committed独立targetの恒久smokeを残す。task local commitと途中push無しは全子に適用する。
