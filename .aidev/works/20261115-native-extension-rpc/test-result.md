# 検証記録

## T1

- native JSON 9、RPC/controller 68試験成功。raw: t1-native-json-tests.txt / t1-rpc-tests.txt。controller libのconfig旧oracle試験はfeature結合で付随実行されるがnative受入条件には使わず、次config workで撤去する。
- release隔離Rust/Node peer: requests/json-boundary/controller/inputの4種類成功。t1-*-peer.txt。実stateや稼働serverは触らない。
- workspace all-feature/all-target checkとhost clippy -D warnings成功。最終静的検証はT2で証跡保存。
- T1 R1のclosed identity試験補強: 入力data/token/secretが出力へ漏れない完全5項目比較。新たな実装修正はなく、既存の絞り込みを一時撤去してcargo testで再build。負対照101 (t1-closed-negative.txt)、元bytes完全restore SHA256 2a29e95fd4b35cf7f965cc1516bace25a6b5a963fb0826a401f45e4ca4cd8049、正対照0 (t1-closed-positive.txt)。生出力を両ファイルに保存。

旧config/approval/state/launchとprotocol旧共通moduleは後続。全製品は未完成、正式性能未測定。

## T2
workspace --all-features --all-targets check、host/protocol all-feature all-target clippy -D warnings、cargo fmt -- --checkとproduction --rpcのrelease起動は成功。生出力t2-workspace-check.txt/t2-clippy.txt/t2-fmt.txt/t2-production-rpc.txt。root audit t2-audit.txt: RPC対象旧型/normalize参照なし、固定参照HEADとtracked clean確認。

## 起動確認（smoke）
committed HEAD50da424の外部detached worktreeで全7入口を実行。configのbytes/SHA256完全復元、実state不使用。external-smoke-env.json参照。

```text
smoke: 20261115-native-extension-rpc
$ cd /tmp/soda-native-rpc-external-_ifl5cq7/worktree && ./scripts/smoke --auth
native auth smoke: pass (production auth, fresh/login/cookie/save/restart/reset/logout)
$ cd /tmp/soda-native-rpc-external-_ifl5cq7/worktree && ./scripts/smoke --session
native session smoke: pass (fresh UUID/workspace/panes/split/group/focus/roundtrip/invalid-reference)
$ cd /tmp/soda-native-rpc-external-_ifl5cq7/worktree && ./scripts/smoke --frames
native frame smoke: pass (file/hex, raw bytes, UUID/Unicode/BOM/errors; 15 invocations)
$ cd /tmp/soda-native-rpc-external-_ifl5cq7/worktree && ./scripts/smoke --lines
native line smoke: pass (CRLF/BOM/invalid/partial/overflow/recovery; 7 invocations)
$ cd /tmp/soda-native-rpc-external-_ifl5cq7/worktree && ./scripts/smoke --streams
native streams smoke: pass (UTF8/CRLF/BOM/chunk/overflow/recovery/logs/sanitize/EOF)
$ cd /tmp/soda-native-rpc-external-_ifl5cq7/worktree && ./scripts/smoke --json
native JSON smoke: pass (standard Value/UTF8/integer/f64/roundtrip/duplicate/node/output limits)
$ cd /tmp/soda-native-rpc-external-_ifl5cq7/worktree && ./scripts/smoke --rpc
native RPC smoke: pass (owned values/integer/Unicode/reply/notification/queue/limits/reset/stop)
smoke: pass (exit 0, 7 本)
```

## 受け入れ基準ごとの判定
- AC1: pass — native正負/整数/Unicode/制限とroot依存audit。
- AC2: pass — decoder/reply/counter/queue単体とRust/Node requests/json-boundary peer。
- AC3: pass — controller model/runtime/IOのscope/所有/失効/取消とclosed公開identity負対照。
- AC4: pass — production rpc、隔離peer、静的検査、外部7入口smoke。fresh finalとlocal着地へ進む。

## 失敗の証跡
通常検証の失敗なし。意図したclosed漏洩負対照の生出力はt1-closed-negative.txt、復元後t1-closed-positive.txt。

## 未検証の穴
config/approval/state/launch旧処理とprotocol旧module削除は次leaf。製品server/Vue/TUI/services、Linux以外、正式性能は親の未完了task。現leafで全製品受入としない。
