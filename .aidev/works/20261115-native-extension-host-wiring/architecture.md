# 構造: native host直接接続

## 概要 / 責務
登録/承認/状態のpure coreと、既存persist/IO/process/controllerの所有を接続する。旧型/旧readerへのadapterや二重readは作らず、Native JSONからvalidated値を直接利用する。未使用artifactの物理削除は次leaf。

```mermaid
flowchart LR
  config[有限same-fd設定read] --> reg[native registration Document/Entry]
  approval[lease下の承認read] --> trust[native trust Document]
  state[disabled native state] --> files[Files/reconcile]
  reg --> files
  trust --> files
  roots[有界FS root/Git no-includes parser] --> files
  files --> desired[Desired Entry/Digest/scope]
  desired --> prepare[Registered resolverとNode/native準備]
  prepare --> check[実fileの再read/hash/承認/disabled再確認]
  check --> fence[同一registry fence]
  fence --> child[UUID child/runと既存IO/request pump]
```

## インターフェース / 依存
- store::config::ConfigLoadはVec<native Entry>とproblem/warning。Native Entryのreadonly getterを全consumerが直接使う。
- store::approval::ApprovalLoadはnative trust Documentとproblem。Record/Decisionのreadonly getterでprune/lookupし、旧ApprovalSetや旧Recordへ変換しない。
- store/controller featureはtrustへ依存し、trust→registration→json、store→persist、controller→processという方向。old config/approval/RawJsonのexport/featureを解除する。
- Registered resolverはnative schema ExecutionからOS PathBuf/argvへの通常変換のみ。Legacy/shell fallbackを削除。trusted LaunchResolver traitは注入境界として保持。
- Config/approval/stateの入力不正を実行許可に変えない。missing初期化だけを通常機能として区別し、corrupt/未知版approvalは非上書き。

## accepted保存 / 失効 / 所有
```mermaid
sequenceDiagram
  participant S as screen API
  participant C as Controller/Registry
  participant W as WriterGate/Pool worker
  participant L as Lease/Atomic file
  participant T as owned tracker
  S->>C: native key/digestと操作
  C->>C: screen/state/digest/epoch検査とslot予約
  C->>W: fence内で保存を受理
  C->>T: callerへ返す前にtrackerをspawn
  C-->>S: WriteTicket（成功ではない）
  W->>L: lease取得と最新current記録read
  W->>W: native pure Changeと出力予算
  W->>L: verify/atomic commit
  L-->>W: 完了または不明/cleanup結果
  W-->>T: worker/commit/settlement
  T->>C: 最終結果まで保持後slot解除/reconcile要求
```

caller dropでaccepted操作を失わない。stopは同じfenceで失効/取消し、開始済syscallやcommit不明を成功/取消済みと決めつけない。既存Uncertain/TimedOut/Cancelled/CommitInProgressとpending trackerを維持する。disable/revokeの受理後run失効と停止、解放は実worker/childの完了まで所有する。

IO packet/worker/send queueの所有・permit、scope/epoch/revision、転送直前再検査はnative型の変更で早期dropしない。Native Data lookupだけでSideEffect許可を代替せず、Authority guardを維持する。

## rootと資源
rootのJSON表現はUTF8・4096bytes、有限canonical metadata/read/mode/owner境界。Git configは64KiB上限後のgix-config no-includes/値eventのみで解析し、別file/git/envへ解決しない。parserの構造を保持せずbare boolを返してdropする。追加crate/版/featureとmicroprobeはresearchに記録し、正式app PSSは未測定のまま。

## 変更単位 / tasksへ
T1は公開型/IO/Controller/launch/全consumer試験をatomicに変更。Runtime/権限/保存境界の独立taskcheckとsource局所負対照。T2はnative production導線と資料/台帳/cross。T3は外部committed13入口/fresh final/local着地で消化。次cleanupで未使用旧source/fixture/toolを物理削除してから親T2を完了する。
