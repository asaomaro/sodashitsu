# 構造: native拡張RPC

## 境界 / 依存方向
protocol::jsonは標準Valueとpure budgetだけ。extension request/replyがenvelopeを扱い、controllerが承認/epoch/pane/revisionとtrusted Portsを結ぶ。process transportの取消・packet permit・子所有は変更しない。config/approval/state/launchの旧型はこのRPC境界へ持ち込まず、後続で整理する。

```mermaid
flowchart LR
  child[子stdout] --> packet[OutputPacketとbyte permit]
  packet --> worker[受理済workerが所有]
  worker --> request[有界parseと所有Request Value]
  request --> handler[trusted PortsとAuthority fence]
  handler --> result[所有Result Value]
  result --> reply[有界encode]
  reply --> queue[TaggedOutbox]
  queue --> fence[送信直前scope/revision/epoch]
  fence --> stdin[子stdin]
```

## 型 / 所有
- Requestは所有Value、bodyとIDの旧UTF16/RawJsonを除去。method/id/paramsは不変参照だけを公開し、Debugをredact。
- process(packet)は引き続きpacketを値で所有し、workerとhandlerの実完了までlexical scopeで保持。所有Valueになったことを理由に早期drop/別taskへ無予算で転送しない。
- trusted handlerの結果はOption<Value>をreplyへmove。envelopeのために大きな結果をcloneしない。全出力をnative有界encodeへ通す。
- registryのSnapshotはimmutable Arc所有を維持。各paneはValueで、受理前に個別/aggregateのnode/depth/serialized bytesを検証してから、scope filterした有界な一覧だけを構成する。
- mailbox/TaggedOutbox/Process queueの件数・byte quotaとmetadata/fenceを保持し、Required enqueue/ack順を変えない。

## 許可と再確認
Portsは信頼されたserver adapter。JSON parse成功は認可ではない。side effect直前にAuthority guardへ戻り、callbackを同期再入しない既存制約を維持する。受理済worker/IOはcaller取消でも所有し、epochを失効してからstop/retireする。

送信前にrun/pane/revisionを再検査。pane一覧はrebuild、stale replyはnot_found、scope外actionは破棄。closed通知の例外は既存pane_closed/out_of_scopeだけ、公開identityへ落としたpayloadに限定する。reasonの変更はValue field置換として重複keyを生成しない。

## 有界性
- inboundは4MiB/depth48/node65536の生成前制限、packet byte permitは処理中も予約。
- outboundはOutbox上限からLF1byteを引き、完成結果だけenqueue。
- pane Valueはdepth46、aggregate nodeはMAX_NODES-64、serialized snapshot合計4MiB。Value検証/使用node数はcoreのpure validateから得て、巨大なaggregate clone前に拒否する。
- feature displayは64KiB/depth46/node(MAX_NODES-256)で、hello/result wrapperの余白を確保。
- trusted handlerのValue構築そのものはadapter責務。境界は返却値を検査し、任意Rustコードの全割当やOS sandboxを保証しない。

## 変更単位 / 検証
T1はpublic型と全Rust consumer/peer/cfg/featureをatomic置換し、Native JSON inspectを含め重要taskcheckへ。T2はproduction RPC入口/資料/親進捗。旧共通module削除は別workへ分ける。crossは型/予算/所有と導線の横断、fresh finalはscope/権限/失効/accepted intentを全体で点検する。

設計からの逸脱なし。新たな相互依存や継続的な旧adapterは導入しない。
