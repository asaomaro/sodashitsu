# レビュー記録

## タスク点検ログ

### T1 R1 — 独立Terra medium

```
CHECK: ok
FINDINGS: 0
```

対象はprotocol/server横断購読の未コミット差分のみ。normal資格、1WS所有、weak世代、解除・置換・失効と既存workspace購読の独立を点検。root固定ソース t1-formatted-v1 (1840 inputs / SHA256 055c91b1e91edd6b4fab1bcbe14639fa8683f8ed76dc2bfb09e99ea8b927ec0c)。この時点でprotocol通知21件pass、server通知試験はコンパイル中であり完了判定はまだ行っていない。

### T2 R1 — 独立Terra medium

```
CHECK: ok
FINDINGS: 0
```

対象はT2のcrates/tui差分のみ。same-WSのon-demand購読、解除ACKの照合、選択の完全な所属、共有判断、入力復帰、既存scopeを点検。root候補 t2-formatted-v2（1842 inputs / SHA256 a51f6976e3bb089b1e954a6afdb1a874986af6e19f8c860f08adebab10815a73）。この時点でTUI release試験はコンパイル中。
