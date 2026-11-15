# 検証記録

## T1
- native core6/store6とcontroller Files/Runtime/Libの関連試験、release Rust/Node controller peer成功。受入証跡はt1-restored-*.txtを使う。元のt1-*.txt通常pipelineと負対照の実行が一部重なったため、元結果を受入に使わず、全pipeline終了後に復元source SHAを各実行前後に検査して再実行した。
- native stateの既存corrupt書換拒否分岐だけを旧自動修復へ戻し、cargo test再buildで非上書き試験が101。生出力t1-corrupt-negative.txt。exact bytes復元SHAはt1-corrupt-restore.txt、復元後再build/test0はt1-corrupt-positive.txt。
- workspace all-feature/all-target checkは成功。最終静的検証/旧state依存auditはT2で証跡保存。旧oracleは受入に使わない。
