# レビューガイド: machine pure core

## 変更概要 / 目的
登録/操作入力、SSH内部wire、byte accounting/known receiptを新native形式のpure crateへ分離した。actual SSH/auth/HTTP/Vueを受入したものではなく、親T1のproducer。

## 重要ポイント
- profile/catalogとprivate DTOはcanonical UUID/strict JSON/UTF8 byte予算。remote directoryをSSH commandへ結合する経路を作らない。
- Decoderはheader検証後にだけ有限payloadを取り、invalid/partial EOFでその物理streamをpoison。Control/Frame/ResumeTokenは秘密をDebug/Serializeへ流さない。
- Flowのringはframe件数で増幅しない。DataWrite/ControlWriteはphysical writerが実settlementまで持つ。Window/Closedがwriter完了通知より先に届くraceをpendingで扱い、credit/slotを早く返さない。
- 同時Closeでは開始したCloseのwrite完了/対応ACKとpeer CloseへのACK/実stream終結の連言を検査する。点検で見つかった2件をnamed regressionと旧判定変異で固定した。
- Bookはactual host ownerを入力にする15分の窓。保存effect/unknown/cleanupと取消intentを分ける。actual Auth/current/IOの証明をpure boolで代用しない。

## 処理フロー
```mermaid
flowchart LR
 Native[private profile / catalog / request] --> Host[actual host owner current checks: 後続]
 Host --> Control[strict control / private capability]
 Control --> Writer[control優先 / fair data / seqを直前付与]
 Writer --> Bytes[36byte header + bounded payload]
 Bytes --> Decode[finite decoder / poison on invalid]
 Decode --> Flow[byte credit / pending ACK / close settlement]
 Flow --> Host
```

## 主要箇所
- `crates/machines/src/profile.rs` / `registry.rs` / `operations.rs`: 現入力と保存schema。
- `crates/machines/src/wire.rs` / `control.rs` / `token.rs`: wire/秘密の境界。
- `crates/machines/src/flow.rs`: ring/credit/close/actual settlement。
- `crates/machines/src/operations/book.rs`: finite receipt/保存effect。
- `scripts/smoke_machine_core.py`: private actual codec process（SSH/認証を偽装しない）。

## 制限
formalはc97f929の外部committed source/独立targetで40契約＋正常process1/拒否process5。guard29件。SSH/OS/auth/server/Vue/CLI結合とother OS/正式性能は未受入。詳細はtest-result.mdと親tasks。
