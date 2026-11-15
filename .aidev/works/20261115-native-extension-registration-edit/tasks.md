# 親タスク: 登録編集APIのproducer→consumer

## split判定 / 順序
高結合の保存producer→認可/HTTP consumerで、FS安全/現在model/actor所有/公開API/実peerを合わせ26–32files程度と見込む。保存だけでは本要件の認可されたHTTP操作が完成せず、相互契約の共同検証が必要なため、01-store→02-apiの単層subtaskへ分割する。独立するVue editor/package/servicesは別leafのまま。子のscopeは本書で凍結し、子はtasks/coding/test/reviewのみ。実装はroot直列、各重要taskの点検・cross/fresh reviewのみ別context。各task local commit、途中push/PRなし。

## 子の境界 / 契約
- 01-store producer: current Document::plan_edit/RegistrationEdit、opaque SourceVersion、ConfigLocation/ConfigSnapshot、ConfigEditStore.inspect/edit→既存Operation/WriteOperation。stable FD read、pinned child初期化、guarded commit/CreateOnlyとfile effect/cleanupを提供。固定StoreError追加による現在consumerの網羅的map整合だけは含める。HTTP/Registryの新target/Descriptor/画面を実装しない。見込13–16files。
- 02-api consumer: 01-storeの値を使い、Registryの現在workspace/rootをbound target化。screen/単一write/対象run失効/既存trackerへ結線し、Host queue8・Descriptor/journal32・新read/edit/operation HTTPを提供。既存strict controls responseを変えず、実Rust/Node peer/実WS grantで結合する。store/persist契約の変更が必要なら親designへ戻し、子内でscopeを増やさない。見込14–18files。
- 01→02の契約は親design/architectureが正典。単独の子testが未検証の認可/HTTP/process結合を代弁しない。明示の穴を各test-resultへ記録し、親testで閉じる。

## リスク / 留意点
旧reader/本体converterは作らない。raw nested JSON/current合計、source versionとmissing初期化、group-write readとedit permission、cooperative/非協調writerの保証範囲、file effectとprocess一時停止、停止中lease/accepted IOの所有を混同しない。最大roundは据置き、報告前に指摘を直さない。negative中は他edit/build/test/reviewerを重ねない。

## テスト方針
- 01: Documentの他Entry/順/ID/scope/byte/Unicode、実file version/manual変更、不正/unknown/symlink/uid/mode、stable read、pinned child、新規fileのCreateOnly競合、cancel/commit-in-progress/cleanup、cross-store同token race、current error consumer compile。
- 02: 実screen/別session/偽/closed/失効、既知workspace root/別root/消滅/未解決、nested重複/unknown/body128KiB限定、queue/journalの拒否/Starting/ticket/TTL/domain、実Rust/Nodeと未承認project/new digest/削除/他run、保留IOのcaller取消/停止とlease。
- 子の終了smokeは対象sliceの終了commandへ限定し、aidev smoke経由の一時configをexact復元してscope/生出力を残す。01の新保存は既存--configへ実例を接続し恒久化。02は--extensionsへ新HTTP testを接続。親でcommitted外部独立targetの全18smoke/既存Vue40browserを検証し、全体テストを理由なく重複させない。
- parent fresh finalは全差分と8AC/子test-resultの未結合を確認する。修正が出たら原因の子codingへ戻し、修正差分も独立再reviewする。

## メタチェックリスト
- [x] T1: 01-storeの保存producerを子reviewまで完了する
  対象: research A1–A3/A6、design「保存core」「安定read / child初期化 / 条件付きcommit」、子01-store
  依存: なし
  AC: AC1, AC2, AC3, AC5, AC7, AC8
  検証: 子のcurrent model/実IO/例smoke、重要taskcheck/cross/子独立review。親は認可HTTP/実peer結合を未完了として扱う。
- [x] T2: 02-apiの認可・target・所有・HTTP consumerを子reviewまで完了する
  対象: research A4–A6、design「Controller」「Host」「HTTP」、子02-api
  依存: T1
  AC: AC1, AC2, AC3, AC4, AC5, AC6, AC7, AC8
  検証: 子のactor/protocol/実HTTP・WS/実peer、重要taskcheck/cross/子独立review。01契約を変更するなら親へ差し戻す。
- [x] T3: 親の結合test/fresh finalと受入・着地を完了する
  対象: 子test-resultの未検証結合、requirementsのAC1–AC8、scripts/smoke/外部committed driver、親test-result/review/利用者文書とnative-sodashitsu T7進捗
  依存: T1, T2
  AC: AC1, AC2, AC3, AC4, AC5, AC6, AC7, AC8
  検証: このtaskは親test/review/deliver工程で消化する（親codingは作らない）。committed独立target全18smokeと既存Vue40browser、全8AC、新規context全体review、strict verify、local deliver。子の保存成功だけで製品API完成と扱わない。
