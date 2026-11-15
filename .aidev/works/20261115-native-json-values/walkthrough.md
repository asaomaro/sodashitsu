# レビューガイド: native有界JSON

標準serde Valueを使う独立parser/encoder。旧UTF16/ECMAScriptへ委譲するadapterではない。各DeserializeSeedが生成前にnode/depthを消費し、mapはdecoded keyの重複を拒否する。通常syntax/UTF8はserdeを使う。

```mermaid
flowchart LR
  bytes[有界bytes] --> seed[depth/nodeを消費するSeed]
  seed --> value[標準 Value]
  value --> validate[出力時のdepth/node検証]
  validate --> writer[有界標準serializer]
  writer --> text[完成Stringのみ返す]
```

input4MiB/output8MiB、default depth48、硬いdepth64/node65536。整数型とf64を保持し、無制限なtree生成後の判定や独自JS正規化をしない。writerは確保/追加前の容量検査と部分結果の非公開を担う。

旧moduleは次consumer切替後に削除する。新core単独の検証を親T2や製品全体の完成とは扱わない。
