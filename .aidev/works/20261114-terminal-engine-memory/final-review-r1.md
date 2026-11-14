CHECK: findings
FINDINGS: 1
- [should] manifest保存entryのhashだけを検証し、child createRequireの現在解決先が同じか保証しない。旧entryを残してnode_modules symlinkを変更すると別版を計測できる — tools/perf/terminal_engine_memory.py:184 [conv:-]

その他の内部整合指摘なし。独立fixtureで再現、72trial/108phase/540sample/統計/raw監査一致。既存実測値を否定する指摘ではない。
