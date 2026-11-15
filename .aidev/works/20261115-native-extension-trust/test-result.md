# 検証記録

## T1
native trust11試験とDoc compile-fail3試験（登録2+trust1）成功。t1-trust-tests.txt/t1-doc-tests.txt。scope/root/全field/hash、default/許可順、同digestDeny/時計逆行、非変異lookupとdecision置換後のprevious非権限、revoke2種、u64MAX、strict必須field/shape/snapshot整合、256上限で非間引き/元値保持、input/depth/node/canonical膨張を確認。

固定SHA256 vectorはPython標準hashlibでdomain/scope/root長framingと手製native Entry canonical値から独立計算し、Rust試験へ固定。旧Node/原典oracleではない。全consumer compiler/host clippy -D warnings成功。新規pure coreの通常検証で失敗なし。旧Store/controllerへの結線は次work。

## T2
全consumer compiler/host clippy -D warnings/fmtとtrust-only production release起動成功（t2-*.txt）。root auditで旧型/reader/旧hash/日付/launchへの依存なし。旧consumer直接切替は次workとして資料と親進捗を同期。

## 起動確認（smoke）
committed1c84b46の外部detached worktreeでnative10入口。config完全bytes/SHA復元。external-smoke-env.json。

```text
smoke: 20261115-native-extension-trust
$ cd /tmp/soda-native-trust-external-vv6wtgr_/worktree && ./scripts/smoke --auth
native auth smoke: pass (production auth, fresh/login/cookie/save/restart/reset/logout)
$ cd /tmp/soda-native-trust-external-vv6wtgr_/worktree && ./scripts/smoke --session
native session smoke: pass (fresh UUID/workspace/panes/split/group/focus/roundtrip/invalid-reference)
$ cd /tmp/soda-native-trust-external-vv6wtgr_/worktree && ./scripts/smoke --frames
native frame smoke: pass (file/hex, raw bytes, UUID/Unicode/BOM/errors; 15 invocations)
$ cd /tmp/soda-native-trust-external-vv6wtgr_/worktree && ./scripts/smoke --lines
native line smoke: pass (CRLF/BOM/invalid/partial/overflow/recovery; 7 invocations)
$ cd /tmp/soda-native-trust-external-vv6wtgr_/worktree && ./scripts/smoke --streams
native streams smoke: pass (UTF8/CRLF/BOM/chunk/overflow/recovery/logs/sanitize/EOF)
$ cd /tmp/soda-native-trust-external-vv6wtgr_/worktree && ./scripts/smoke --json
native JSON smoke: pass (standard Value/UTF8/integer/f64/roundtrip/duplicate/node/output limits)
$ cd /tmp/soda-native-trust-external-vv6wtgr_/worktree && ./scripts/smoke --rpc
native RPC smoke: pass (owned values/integer/Unicode/reply/notification/queue/limits/reset/stop)
$ cd /tmp/soda-native-trust-external-vv6wtgr_/worktree && ./scripts/smoke --state
native extension state smoke: pass (current schema/keys/roundtrip/enable/retention/strict reject)
$ cd /tmp/soda-native-trust-external-vv6wtgr_/worktree && ./scripts/smoke --registration
native registration smoke: pass (Node/native argv/main-view/views/permissions/defaults/roundtrip/strict reject)
$ cd /tmp/soda-native-trust-external-vv6wtgr_/worktree && ./scripts/smoke --trust
native trust smoke: pass (fingerprint/scope/key/approve/deny/previous/roundtrip/revoke/current schema)
smoke: pass (exit 0, 10 本)
```

## 受け入れ基準ごとの判定
- AC1: pass — 独立SHA vector/全field変異/scope/root/instance keyとdisabled state整合、旧依存audit。
- AC2: pass — native11/compile-fail doc3、単一decision/previous/lookup/時計逆行/整数境界/strict必須field/全予算/上限時非間引き/元値保全。
- AC3: pass — production trust-only/static/cross/外部10入口。fresh final/local着地へ進む。

## 失敗の証跡
このworkの通常検証では失敗なし。新規pure modelで旧readerと比較する受入や既存不具合fixは行わない。

## 未検証の穴
旧Store/controller/config/approval/launchはまだ新coreへ接続されていない。次workで直接切替し旧型/reader/日付/implicit shell/RawJsonを削除する。実server/Vue/package/services/他OS/正式性能は親未完了。
