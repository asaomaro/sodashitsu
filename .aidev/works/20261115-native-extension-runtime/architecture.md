# 構造設計: 拡張サーバowner

## アーキテクチャ概要
```mermaid
flowchart LR
  HTTP[認証HTTP] -->|8件queue / secret再検査| Owner[拡張owner]
  Domain[Hub.changed] -->|coalesced current snapshot| Owner
  Owner --> Controller[既存Controller / NoServices]
  Controller --> Node[Node.js拡張]
  Controller --> Native[native拡張]
  Owner --> Lease[StateFiles Arc / server.lock]
  Transport[transport shutdown] -->|wait_stopped| Owner
```

## コンポーネント / モジュール
- runtime/extensions.rs: Host（同期観測と受付）、Worker（実行・domain反映・取消耐性・終了所有）、Guard（パニック/abortの停止要求）。既存extension-hostの型・通信・承認を変えない。
- runtime/mod.rs: Hub作成後、canonical state pathと現在URLからHostを作成しSharedへ所有。HostはSharedを参照せず循環を作らない。
- storage.rs: StateFilesのcanonical directoryを内部getterで渡す。WorkerがArcを保持し、終了期限超過でも所有を失わない。
- http.rs: 共通admit/auth境界、入力型、HTTP状態マッピング。controller非同期APIは直接呼ばずHost.callへsecretとoperationをmove。
- transport.rs: 終了時の接続drain/clients/panes/authにextensions.wait_stoppedを加える。共通10秒deadlineはWorkerをabortしない。
- 根拠: designの既存事実節とresearch F1/F5–F8。新規責務は本節で定義する。

## インターフェース / データモデル
HostはController clone・bounded Sender・JoinHandle・startup状態を持つ。WorkerはController clone、Receiver、Clients/AuthService、StateFiles Arc、domain watch、startup状態を持つ。OperationはReload/Restart(key)/Log(key)、Jobはsecret/operation/oneshot reply。body/key/responseはdesignのcurrent APIだけ。

## 処理フロー / シーケンス
1. 初期SessionDocumentをSessionSnapshotへ変換・publishしownerをspawn。ownerがstart完走、ready/problemを更新。APIはreadyから初期読込完了を判断できる。
2. domain変更は最新watch値をpublish。管理要求では再認証とRunningを確認し、最新domain反映後に処理。受理したjobはcaller取消でも処理し返信の送信失敗は破棄して次へ進む。
3. start/reload/restartを所有している間の停止通知はfutureをdropせずstop_nowで失効させ、その同じfutureを完走させる。停止後新jobを受理せず、queuedはClosedとする。
4. Controller.stopでプロセス報告を回収し、そのcompleteは保存する。内部workerが残る間もStateFilesを保持。子/IO/request/management/poll/writeが0/falseへ収束してから、stop報告が不完全ならErr、完全ならOkでjoinを完了する。10秒を越えたtransportの戻り値はShutdownIncompleteで、Workerの所有は継続。
5. GuardはController/Clients/StateFilesを含む回収bundleを保持する。正常完了で明示disarm。panic/abort時Dropはstop_nowとClients.faultの後、bundleを独立の回収taskへmoveし、同じstop/資源収束処理を実行する。元Workerがdropされてもleaseを保持する。Tokio runtime自体の強制終了/OSプロセス終了はgraceful完了保証の範囲外（既存process guardの制約）。

## 設計判断
HTTP taskを処理ownerにしないのはcaller取消を境界にしないため。独立state/session/home推測を行わず同じstate_dirを使用し、現在形式保存と単一lockを対応させる。イベント駆動watchを追加し既存controllerの有限maintenance以外のidle pollを増やさない。終了後のresources収束確認のみ短い待機を行う。

## tasksへの申し送り
T1: owner/起動/終了・domain snapshot・最小の実サーバ停止試験。T2: HTTP入力/認証/管理結線と実HTTP検証。T3: 実Node/native・変更/未承認/scope/取消の追加試験、文書・外部smoke。重要なT1/T2は個別taskcheck、T3 test/docのみならcrossへ集約。最後のfresh全差分reviewは必須。
