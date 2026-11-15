# レビューガイド: native session domain

旧Node保存形式を再現するValue normalizerを削除し、Rust版自身の型付きcore snapshotへ置換した。新規UUIDを発行し、読取時の再採番はしない。

```mermaid
flowchart LR
  builder[公開構築型 Snapshot] --> check[new 検証]
  wire[current JSON] --> parse[typed parse]
  parse --> check
  check --> doc[不変 SessionDocument]
  doc --> output[有界 JSON writer]
```

`model.rs`はrequired nullable fieldを含む型、`validate.rs`は全体ID一意性・layout葉集合と所属、`lib.rs`はbyte/depth/wire境界を担当する。型からの構築とJSON読取は同じsemantic検証と出力上限を通る。未知fieldを除去して救済する分岐や旧API shimは無い。

native session_smokeはfixtureを読まずmemory内で完結し、authとともに現行smokeへ登録した。core以外のサービス状態は親workに残る。製品serverの起動/保存/復元を受入済みとは扱わない。
