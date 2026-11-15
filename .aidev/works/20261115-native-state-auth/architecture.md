# 構造: native認証状態

## 境界
既存auth actorの所有構造を保持し、value/時刻/世代とconsumerをatomicに置換する。crypto blocking componentを消し、標準primitiveだけを同期利用する。

```mermaid
flowchart LR
  Input[current canonical Secret] --> Handle[bounded admission / fast state]
  Handle --> Actor[owned FIFO actor]
  Actor --> Hash[getrandom / SHA256 / ct compare]
  Actor --> Data[current typed AuthData / epoch ms / UUID]
  Actor --> Store[AuthStorage port]
  Actor --> Lease[owned revocation lease]
  Handle --> Lease
  Lease --> Sink[RevocationSink]
```

## モジュールと更新
- secret/crypto: canonical43ASCII Secret、32byte verifier、CSPRNG、定時間比較。旧CryptoPool/Derivation/scrypt/salt/hex helpersを削除。
- data: deny_unknown_fieldsのWire/Credential/Session、schema_version1、UUID generation、u64日時、重複verifier拒否。serde直接parseで旧shapeの推測をしない。
- model/state/worker: memo/live keyはverifier配列、generationはOption<Uuid>、clockはu64。prune/touchはnative数値のみで、epoch0救済/日時format/Map重複集約を削除。awaiterはstorageのみ。
- cookies: native namespace/ASCII OWS/canonicalSecret/重複拒否。JS URI/trim処理を削除。
- ports/operation: trusted storage/sink、accepted intent/待機完了の契約を保持。reset/Logout lease・receiver guard/admission fenceを維持する。
- tests: 旧trace/captureを削除してnative正負とlifecycleへ置換。commonはmemory store/events/callだけ。
- release: production auth featureだけのauth_smokeをcommitted外部worktreeから実行。新規stateとnative再初期化を使い、Node/実state/file/networkに依存しない。

## 値と所有
private Token/Session型からだけ現行Wireを作る。Secret::parse/from_bytes以外のunchecked constructorを持たない。Verifierは固定配列で型を表現し文字列prefix変換をしない。generation UUIDはCSPRNG16bytesから生成し、missing/blockedはNone。通常のmissing state初期化は保持する。

保存snapshotをmutation lock中に捕捉し、lock外でawait。受理済requestと失効leaseをcallerから独立に所有。終了guardはReceiverを所有しclosingをstate mutexで立ててからlock外でdrain。admissionは同mutexをsendまで保持。value型変更でこのconjunctionを崩さない。

## 分割
T1でvalue/actor/全consumerを直接置換し、compile可能な単位で重要taskcheckを行う（互換shimで二段階にしない）。T2で専用oracle削除・native release/docs/依存auditと適切なchecksを確定。T3でcross/外部smoke/fresh final/local着地。domain旧readerと他領域の互換codeは親の残taskとして明記し次workへ続ける。
