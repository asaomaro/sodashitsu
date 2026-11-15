# レビューガイド: 保存session domain

## 変更概要 / 目的
旧schema1の保存文書を受理・正規化する純粋Rust境界を追加。一般ID/名前/並びを維持し、後続serverで復元できる形へ進める。実stateへの読書きや起動は含めない。

## 重要ポイント
原典schemaは一様に厳格ではない。通常objectのunknown除去、assistant/terminalのstrict、groups欠落default、sidebar/repoGroupsだけcatchを区別する。viewが無い旧tabの緩い参照条件を勝手に強めない。文字数は現行Zodのcodepoint単位で、UUID max特殊値の大文字は原典同様拒否する。

## 処理フロー
```mermaid
flowchart LR
  Raw[bytes] --> Limit[4MiB / depth48]
  Limit --> JSON[JSON parse / node131072 / binary64]
  JSON --> Schema[private normalizer / related invariants]
  Schema --> Valid[immutable SessionDocument]
  Source[frozen AST / Zod329cases] -. compare .-> Valid
```

## 主要な変更箇所
- `crates/domain/src/lib.rs:33`: parse入口、未検証constructor無し。予算はunknown値にも先に適用する。
- `crates/domain/src/schema.rs:20`: required/optional/defaultとstrict/stripの組立。
- `crates/domain/src/schema.rs:202`: view/display anchorが有るtabだけ集合整合を検査。
- `crates/domain/src/schema.rs:312`: assistantのstrict構造・device小文字化・base36名一致。
- `crates/domain/src/schema.rs:386`: 任意2fieldだけの救済とroot schema1。

## リスク / 制限
固定予算、escaped lone surrogate/未知値非有限数値の明示拒否2件は原典との差。成功結果を起動/認可と解釈しない。全保存復元・IO・認証・HTTP/WSの製品受入は後続T6。corpus329case/97受理232拒否と2差をfixtureに保持し、source hashesはrootが照合済み。
