# レビューガイド: actual artifact runtime

## 目的と接続
Coreのstrict値／pinned FD／owned IOを、実run・現在app/view binding・明示project・script設定に結び付ける。新しい永続台帳や旧readerを作らない。

```mermaid
flowchart LR
  Ports[実ScreenPorts / RunContext] --> Guard[Authority → Source → Display gate]
  Guard --> Ref[有限entry / pending / stream UUID]
  Source[Sourceのinstance別世代] --> Guard
  Policy[実script設定version] --> Guard
  Ref --> IO[Core IO owner / pinned FD / pread]
  HTTP[GET / HEAD bearer] --> Guard
  IO --> Final[IO後の最終current検査]
  Final --> HTTP
  Stop[stop / scope / expiry / cancel] --> Ref
  Stop --> Join[Core join + StateFiles lease]
```

## 非自明な点
- `runtime/panes/source/artifacts.rs`: 所有projectionの固定32byte fingerprint＋最後の変更revision。中間project変更が元へ戻っても旧参照を復活せず、labelやfocusの変更では世代を変えない。
- `runtime/artifacts/targets.rs`: versionは許可型ではなく実Authority／同Source snapshot／script gate内で比較する。script許可の往復も古いTargetを拒否する。
- `runtime/artifacts/body.rs`: Entryは選択FDを持ち、Body LeaseはWeakBroker＋UUIDだけ。最初のstat後はHEADも再検査、pread後はchunkを渡す直前にも再検査する。
- `runtime/artifacts/owner.rs`: 参照無しのidle tickを休止。取消／期限と実IO完了を区別し、通常停止とpanic-abort cleanupでCore joinまでStateFilesを保持する。
- `runtime/assets.rs`／`http/artifacts.rs`: script frameだけ現在検証Hostのartifact pathを許可し、全artifact応答へopaque sandbox。既知bearerの直接読取／自己navigationの限界は隠さない。

## 根拠と限界
201server lib／18負対照／外部2入口と重要taskchecks／crossをtest-resultで対応付ける。WebRTCは実測で未遮断であり、通常HTTP系CSPと全ネットワーク遮断を混同しない。実SDK NDJSONとservedブラウザ／keyboard／focusは03・親へ残す。Rootの一次照合を独立レビューへ丸投げしない。
