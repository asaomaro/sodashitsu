# 子タスク: 登録編集の認可・target・所有・HTTP consumer

## 継承scope / 実装方針
親design/architecture/tasksの02-api境界と01-storeのreview済みpublic契約を継承する。新しいleafへ再分割せず、Vue editor/package/業務serviceは追加しない。既知workspaceの現在bindingを一つのRegistry fenceで捕捉し、同じwrite admissionで再検査する。current保存APIと既存WriteTicket/tracker、Host queue8/journal32へ接続し、新namespaceだけを公開する。既存controlsのwireを維持する。

## 順序とリスク
下の依存に従って直列。rootが一次source照合/実装、別contextは独立点検だけ。T1–T4は状態・認可・protocolの重要taskcheck、T5の試験/文書はcrossへ（製品修正が出たら重要taskcheckを追加）。T5でHTTPのcanonical UUID境界を修正したため、T5も重要taskcheckを実施する。正式test R1で接続枠解放のshutdown競合を検出したため、T5の修正差分を再点検する。各taskの検証後にlocal commitし、途中pushしない。

任意root/path/cwd fallback、偽のscreen許可、初回引継ぎ/旧format/互換readerを作らない。accepted IOは捕捉したrootへ固定し、後のworkspace変更でretargetしない。保存失敗でも対象runの一時停止があり得ることとfile effectを区別する。projectの新digestを自動承認しない。失効と結果不明を未実行とみなさない。

## テスト方針
純粋binding/同lock再検査→controller actual file/ticketと対象run→Host session/grant/queue/journal→認証HTTP/実WS/実Rust・Node peerの順に確認する。新しいraw JSON経路はnested duplicate/shape/depth/node/128KiBの境界を検査し、既存8KiB制限を維持する。IO lockで保留し、応答drop/close/stop/known-ID/resultdomain/TTL/capacity/二重送信を区別する。重要修正はfix-only負対照で実build→失敗→source bytes/SHA厳密復元→再build正対照とし、他のedit/build/test/reviewerと重ねない。

## チェックリスト
- [x] T1: 現在workspaceの登録target捕捉とwrite admission再検査を提供する
  対象: 親research A4 `crates/extension-host/src/controller/model.rs::{Registry,RootBinding,admit_write}`、新`controller/registration.rs`のbounded selector/bound値、`controller/mod.rs`、既存`actions.rs`のadmit_write条件引数の機械的接続、`runtime.rs::Error`、`reconcile.rs::Files`のConfigEditStore所有、`tests/controller_model.rs`と必要なprivate model試験
  依存: なし
  AC: AC1, AC3, AC4, AC6, AC7, AC8
  検証: user/既知project/未解決/消失/不正UUID、snapshotとrootsを同fenceで結ぶこと、folder/root差替え後のadmission拒否、通常control/prune条件の保持、同epochでもbinding変更を検出。重要taskcheck後commit。
- [x] T2: current読取・画面認可付き編集を既存write trackerへ接続する
  対象: 親research A4 新`controller/registration.rs`、`actions.rs::{screen,start_write_checked}`、`runtime.rs::{Shared,Controller}`、`reconcile.rs::Files`、`tests/controller_files.rs`/`tests/controller_runtime.rs`と新`tests/controller_registration.rs`
  依存: T1
  AC: AC1, AC2, AC3, AC4, AC5, AC6, AC7, AC8
  検証: 実fileのread無publish/無初期化、write slotとscreen/target再検査、実ticket/完了時刻/settlement、同値replace/Addで無用なisolateなし、Replace/Remove対象runだけ停止・再読込、project新digest未承認・別root/run保持、受理済みroot不変/停止回収。重要taskcheck後commit。
- [x] T3: Host queueと有界journalで登録保存の意図・結果を所有する
  対象: 親research A5 `crates/server/src/runtime/extensions.rs::{Operation,Host::call,run,settle}`、`extensions/control.rs`と新`extensions/registration.rs`、`extensions/journal.rs::{Record,Journal}`、`extensions/tests/controls.rs`と新`extensions/tests/registration.rs`、必要なruntime errorの網羅的consumer
  依存: T2
  AC: AC1, AC2, AC3, AC4, AC6, AC7, AC8
  検証: 実grantの同session/dequeue/effect owner確認、readでpublishしない、queue permit→journal reserve→send、bounded metadata Descriptorと旧Control応答不変、domain別404、既知拒否のterminal化、Starting未知/ticket継承/queued close/TTL32件、caller dropとshutdownでaccepted仕事/leaseを失わない。重要taskcheck後commit。
- [x] T4: 新namespaceの認証HTTPと限定された大入力を公開する
  対象: 親research A5 `crates/server/src/runtime/http.rs::{admit,extension_json,extension_operation,router}`と必要なら新`http/registrations.rs`、`runtime/mod.rs::Error`、native raw JSONの直接依存を宣言する`crates/server/Cargo.toml`/`Cargo.lock`、親research A6 `tests/extension_common/mod.rs`と新`tests/extension_registrations.rs`
  依存: T3
  AC: AC1, AC2, AC3, AC4, AC5, AC6, AC7, AC8
  検証: `/api/v1/extension-registrations/{read,edit,operation}`のstrict current shape、任意path/root拒否、auth/Host/Origin/query/connectionを大入力前に検査、editだけ128KiB/他8KiB・5秒/10秒維持、raw nested重複/Unicode/depth/nodes、read128KiB/result16KiB、実HTTP/WS/実Rust・Node peerの保存/再起動/承認・削除/known ID。重要taskcheck後commit。
- [x] T5: 所有raceの結合試験・恒久smoke・契約文書を仕上げる
  対象: 親research A6 新`tests/extension_registrations.rs`、`tests/extension_common/mod.rs`、既存`tests/extension_controls.rs`/`extension_runtime.rs`、`scripts/smoke --extensions`、結合点検で発見したcanonical workspace UUIDを守る`runtime/extensions/registration.rs`のHTTP deserialize境界、正式testで検出した`runtime/transport.rs`の接続資源解放待ちと実TCP回帰、`docs/server-runtime.md`/`docs/extensions-registration.md`/`docs/extensions-host.md`、子のscoped外部smoke driver/証跡
  依存: T4
  AC: AC1, AC2, AC3, AC4, AC5, AC6, AC7, AC8
  検証: 保留IO/HTTP receiver drop/画面close/session失効/停止/競合と副作用・既知結果、旧management回帰、現在APIの利用手順・権限/競合/結果不明の限界、恒久--extensionsへの追加、cross、scoped外部aidev smoke、独立子review。試験/docsのみはcross、製品修正はtaskcheck追加。local commit。

## 子の終点 / 親への申し送り
01-storeとconsumerの結合を子で検証するが、全18smoke・既存Vue40browser・親全8ACの最終照合は親統合testで一度だけ行う。未検証の結合は子test-resultに列記して親で閉じる。子review通過後は親カーソルへ自動前進し、停止せず統合test/fresh全体review/local deliverへ進む。子自身にdeliver/PRを作らない。
