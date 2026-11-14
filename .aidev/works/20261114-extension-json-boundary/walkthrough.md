# レビューガイド: JSON境界

## 変更概要 / 目的
原典JSON.parse→JSON.stringify相当の有限なwire正規化と、拡張応答の組み立てを独立libraryに追加する。新しいJS実行環境は持たない。親T4のscope/controller/routingは後続。

## 重要ポイント
- protocol/json_valuesは入力borrow、索引とflat stackを所有し、再帰call/dropを使わない。objectのduplicateは最後の値と最初のordinal、index keysは数値順。
- number_semanticはInfinity/-0を保持。normalizeのnull/0化はwire出力だけ。native handlerの型検証へwire値を戻さない。
- incoming/outboundのinput枠を分離。budgetはwork/output/所有scratch容量で、全RSS上限ではない。outputと組立ての一時コピーは別枠。
- replyはidなしでNone、欠落とnullを区別し、完成lineだけRequired enqueue。LFは既存queue/transportに任せる。decoderのbad-lineは変更しない。

## 処理フロー
```mermaid
flowchart LR
 input[Borrowed validated JSON] --> index[Container index]
 index --> walk[Iterative walker / fallible sort]
 walk --> wire[Bounded normalized JSON]
 id[Validated RequestId] --> reply[Completed reply]
 wire --> reply
 reply --> queue[Outbox / LF charged once]
 queue --> child[Node or Rust fixture]
```

## 主要な変更箇所
- crates/protocol/src/json_values/index.rs: 構文検証済みsourceのspan索引。
- crates/protocol/src/json_values/sort.rs: fallible比較とduplicate/JS順。
- crates/protocol/src/json_values/walk.rs: flat frame/field arenaと予算。
- crates/extension-host/src/reply.rs: response部品の合計work/output枠。
- crates/extension-host/examples/json_boundary_smoke.rs: 実process/decoder/reply/outboxの結線（fixture dispatcher）。

## リスク / 制約
追加の資源拒否は完全互換とは呼ばない。巨大入力のOS資源不足/allocator overheadや実製品hostの権限/async worker/epoch再確認はこのworkで成立を主張しない。原典oracleはrootが固定sourceから取得し、独立reviewでは外部照合しない。
