# 構造設計: native単一成果物配信

## アーキテクチャ概要
純粋current契約とLinuxのFD／有界IOを小さい`crates/artifacts`へ分離し、actual Authority／Source／global script／bearer台帳／HTTPはserverだけが所有する。両SDK作者例とservedブラウザがそのproducerを消費する。filesystemを開けることを製品認可と同一視しない。

```mermaid
flowchart TD
  Examples[Rust / Node 作者例] --> Ports[実ScreenPorts]
  Ports --> Broker[Server artifact Broker]
  Broker --> Authority[実Authority / RunContext]
  Broker --> Source[現在Source / UUID binding]
  Broker --> Display[Display current script gate]
  Broker --> Core[artifacts contract / IoOwner]
  Core --> FS[Linux pinned FD / pread]
  HTTP[GET / HEAD bearer route] --> Broker
  Frame[opaque script / artifact frame] --> HTTP
  Lifecycle[Clients stop / Source / expiry] --> Broker
```
矢印は利用／参照方向。Coreはserver／domain／display／authを依存しない。SDKからserver内部型へ依存しない。

## コンポーネント / モジュール
- `crates/artifacts/src/{lib,types,request,file,io}.rs`（必要なら同責務内で分割）: strict Open／Close／Stamp／Kind／Tokenとlimits、secret非表示error、Linux root／component FD固定、file metadata／read_at、bounded IO worker。SelectedFileはpath／FDをDebugに出さずraw FDを外部へ渡さない。既存protocolのstrict JSON値を利用し、serde一般parserだけでduplicateを落とさない。serverはRequest.paramsの既検査JSONからcurrent commandをdecodeする。
- `IoOwner`: queue8／実行4、request deadlineとcancel、開始済みblocking仕事の全joinを所有。jobはOpen／Stat／Read。応答receiver消失時の値／handleは回収する。SelectedFileは内部ArcでIOjob間だけ共有、read offsetは明示。shutdownで受付拒否→queued cancellation→started join。Kernelが返らなければ完了と偽らない。
- `server/runtime/artifacts`: 実target認可、128／8予約、10/sec/run、4open／4stream admission、15分TTL、stream lease／generationとtimer、Source／Display／Clientsによる失効、accepted openのreply cancellationと全task join。秘密をDebug／errorへ埋め込まない。CoreのSelectedFileはここだけが保持し、HTTP stream objectは保持しない。
- `server/runtime/apps/targets.rs`: binding snapshot helper。pane／instance完全UUIDとadmitted key、current mainまたはanchor view、宣言available、明示project、workspace／tab identityを返す。これ単体は権限でなくactual AuthorityとSource guard内で呼ぶ。
- `server/runtime/displays`: `with_script_enabled` closureをDisplay Model lock内で実行。Artifact brokerから呼び、Display側はArtifactへ依存／callbackしない。設定更新は同lockで直列化する。
- `server/runtime/extensions/control.rs`: connected artifact providerだけmethodsを広告し、handler／stoppedを委譲。実RunContextを渡し、caller paramsのownerを信じない。
- `server/runtime/http/artifacts.rs`と`assets.rs`: strict bearer GET／HEAD、実Header／Host／Origin／namespace／error／body stream、現在許可origin/path限定のscript frame CSP。static／本体は拡張しない。
- 両SDK例／docs／smoke／browser: 同currentstampとbinding、外側のnamed開閉／iframe、遅い結果破棄、focus／input、actualRust／Nodeの結合。SDKの通常call transportは共有しartifact専用Node runtimeを作らない。

## インターフェース / データモデル
型／field／byte／時間／errorはdesignが正典。Core public OpenとStampはsourceを含まず許可型ではない。SelectedFileはimmutable metadataとpinned chainを所有するがSnapshot全量copyではない。Broker CurrentTargetはactualContext＋workspace/tab/pane/instance/projectを固定し、再anchorやproject変更から別対象へ救済しない。ActiveStreamはtoken／generation／offset／開始／lastprogressとstream admission guardのみ。
Brokerの変更はRegistry→Source→Display Model→Artifact Stateで直列化。cleanup／expired sweepはstate候補を先にcloneしてlockを外し、上位guardから再取得する。IO、await、event通知、実FD closeによる外部仕事を上位guard内に入れない。参照削除で最後のFD dropがguard内になる場合は外へretiredを返してdropする。

## 処理フロー / シーケンス
1. Openのstrict値→actual current guard→予約と有限accepted task→IoOwner Open。caller取消の後もaccepted taskと実IOを所有する。
2. IoOwnerがFileのroot／成分／通常file／stampを確認。root／parentが検査中に置換された場合はpinned identityとcurrent pathの再確認で拒否。SelectedFileは開いた当初の全chainを検証できる情報を持つ。
3. BrokerはIO後current guard／deadline／reply生存を再確認し、同予約だけをentryへ変える。send失敗／cancel／失効ならretire、quotaとfileを回収。
4. HTTP初回Stat後GET／HEAD共通のheader確定前current再検査。GETは一回一chunkのowned Read→metadata／current／generation最終検査→commit。body drop後の未完了ReadもIoOwnerがjoinする。
5. close／run stop／source変更／script off／expiry／stream deadlineでcancelを確定し、台帳FDを取り外す。新たなread／openfinalは拒否し、started IOだけ最終joinする。新runや同pathが戻っても旧entryを復活しない。
6. Clients.stopで受付停止→Broker reservation／stream／entry取消→accepted open taskをsettle→IoOwner shutdown/join。既存transportのShared／StateFiles leaseを保持するdrainへ接続する。

## 設計判断
新Coreはfinite DTO／FS／IOだけであり、汎用plugin SDK／capability frameworkにはしない。private persist Poolは現在host共有2枠で、設定保存の所有／policy向け（operation.rs:299, StateFiles.pool）。成果物は別の有限IO4／queue8とし、遅いfile readで認証／保存の2枠を占有し続けない。generic unbounded spawn／caller-owned JoinHandleへの依存は避ける。big JSON化／temporary全量snapshot copy／旧stamp compatibilityは採らない。

## tasksへの申し送り
契約／file／IO、actual runtime／HTTP／CSP、SDK／browser consumerは責務と依存が明確で、全体は数十fileに達する。tasksで3子へ単層分割し、Core producer→runtime producer→SDK/browser consumerの順で共同受入する。親が全12ACとactual producer→consumerを受入し、子は未結合穴を明記する。重要taskにはtaskcheck、全cross／fresh finalと修正再reviewを省かない。各taskをlocal commitし、親deliver後も残task／desktop等へ継続する。
