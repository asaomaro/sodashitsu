# 検証記録

## T1

- native JSON 9、RPC/controller 68試験成功。raw: t1-native-json-tests.txt / t1-rpc-tests.txt。controller libのconfig旧oracle試験はfeature結合で付随実行されるがnative受入条件には使わず、次config workで撤去する。
- release隔離Rust/Node peer: requests/json-boundary/controller/inputの4種類成功。t1-*-peer.txt。実stateや稼働serverは触らない。
- workspace all-feature/all-target checkとhost clippy -D warnings成功。最終静的検証はT2で証跡保存。
- T1 R1のclosed identity試験補強: 入力data/token/secretが出力へ漏れない完全5項目比較。新たな実装修正はなく、既存の絞り込みを一時撤去してcargo testで再build。負対照101 (t1-closed-negative.txt)、元bytes完全restore SHA256 2a29e95fd4b35cf7f965cc1516bace25a6b5a963fb0826a401f45e4ca4cd8049、正対照0 (t1-closed-positive.txt)。生出力を両ファイルに保存。

旧config/approval/state/launchとprotocol旧共通moduleは後続。全製品は未完成、正式性能未測定。

## T2
workspace --all-features --all-targets check、host/protocol all-feature all-target clippy -D warnings、cargo fmt -- --checkとproduction --rpcのrelease起動は成功。生出力t2-workspace-check.txt/t2-clippy.txt/t2-fmt.txt/t2-production-rpc.txt。root audit t2-audit.txt: RPC対象旧型/normalize参照なし、固定参照HEADとtracked clean確認。
