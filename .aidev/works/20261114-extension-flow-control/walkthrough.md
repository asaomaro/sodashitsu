# レビューガイド: 拡張流量制御

## 概要
差分の大半は原典oracleの生成JSON。製品はstdのrate/outboxと既存transportの容量alias。

## 重要ポイント / フロー
- flow/rate.rs: 呼出側時計→旧式のrefill→token拒否またはdebt借入/ceil待機。負量/NaNは入力型で受け取らない。
- flow/outbox.rs: enqueue→古いdroppable除去/同位置coalesce→drop marker→front→transport受付成功時だけack。
- 旧coalesceの上限超過を再現せず、過大な新値をDroppedにする。保持値はBox<str>で余剰capacityを残さない。
- flow/outbox8MiBとtransport stdin8MiBは別予算。RAM上限やhost全体性能の達成とは扱わない。

## 検証 / 残り
原典bucket1,760操作とqueue4trace、全48tests、外部snapshotでsmoke5本。capacity修正のnegative control rawログはtest-result.md。
JSON routing/承認/scope、受信pumpへのrate/timer連結、restart/ログ整形は未実装。タスクcommit0a28aa5/50ebf8e/ccb1496は履歴を保つ。
