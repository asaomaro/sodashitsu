# native server startup review

## タスク点検ログ
- T1 R1 should: actual HTTP caller切断/停止とaccepted auth saveの結合試験を追加。実AuthStorage saveをprivate cfg(test) gateで停止、HTTP待機をabortしてshutdown、settlement前のlease/未停止、release後の保存session1/normal stop/current restartを確認。[conv:-]

- T1 R2 native_rpc_taskcheck: CHECK: ok / FINDINGS: 0。HTTP切断/停止/実AuthStorage gate/leaseと保存の結合を再点検。
