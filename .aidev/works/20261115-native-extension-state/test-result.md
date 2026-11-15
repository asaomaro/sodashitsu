# 検証記録

## T1
- native core6/store6とcontroller Files/Runtime/Libの関連試験、release Rust/Node controller peer成功。受入証跡はt1-restored-*.txtを使う。元のt1-*.txt通常pipelineと負対照の実行が一部重なったため、元結果を受入に使わず、全pipeline終了後に復元source SHAを各実行前後に検査して再実行した。
- native stateの既存corrupt書換拒否分岐だけを旧自動修復へ戻し、cargo test再buildで非上書き試験が101。生出力t1-corrupt-negative.txt。exact bytes復元SHAはt1-corrupt-restore.txt、復元後再build/test0はt1-corrupt-positive.txt。
- workspace all-feature/all-target checkは成功。最終静的検証/旧state依存auditはT2で証跡保存。旧oracleは受入に使わない。

## T2
workspace all-feature all-target check、host all-feature all-target clippy -D warnings、fmtとproduction --state release起動成功（t2-*.txt）。root auditではstate/Store/専用試験の旧型/reader/oracle不在、consumer容量とnative core/Store12+controller27+controller lib13=52試験成功を確認。資料cross R1 should2は同期しR2zero。追加探索1はnative-json.md残存consumer説明（D4）。

## 起動確認（smoke）
committed ec1025eの外部detached worktreeでnative8入口。config完全bytes/SHA復元。external-smoke-env.json。

```text
smoke: 20261115-native-extension-state
$ cd /tmp/soda-native-state-external-ai5gwafl/worktree && ./scripts/smoke --auth
native auth smoke: pass (production auth, fresh/login/cookie/save/restart/reset/logout)
$ cd /tmp/soda-native-state-external-ai5gwafl/worktree && ./scripts/smoke --session
native session smoke: pass (fresh UUID/workspace/panes/split/group/focus/roundtrip/invalid-reference)
$ cd /tmp/soda-native-state-external-ai5gwafl/worktree && ./scripts/smoke --frames
native frame smoke: pass (file/hex, raw bytes, UUID/Unicode/BOM/errors; 15 invocations)
$ cd /tmp/soda-native-state-external-ai5gwafl/worktree && ./scripts/smoke --lines
native line smoke: pass (CRLF/BOM/invalid/partial/overflow/recovery; 7 invocations)
$ cd /tmp/soda-native-state-external-ai5gwafl/worktree && ./scripts/smoke --streams
native streams smoke: pass (UTF8/CRLF/BOM/chunk/overflow/recovery/logs/sanitize/EOF)
$ cd /tmp/soda-native-state-external-ai5gwafl/worktree && ./scripts/smoke --json
native JSON smoke: pass (standard Value/UTF8/integer/f64/roundtrip/duplicate/node/output limits)
$ cd /tmp/soda-native-state-external-ai5gwafl/worktree && ./scripts/smoke --rpc
native RPC smoke: pass (owned values/integer/Unicode/reply/notification/queue/limits/reset/stop)
$ cd /tmp/soda-native-state-external-ai5gwafl/worktree && ./scripts/smoke --state
native extension state smoke: pass (current schema/keys/roundtrip/enable/retention/strict reject)
smoke: pass (exit 0, 8 本)
```

## 受け入れ基準ごとの判定
- AC1: pass — native core6/Store6、state旧型/reader/oracle依存audit。
- AC2: pass — corrupt非上書きの負対照101/復元0、core/storeとcontroller27/lib13、release Rust/Node peer。
- AC3: pass — production state json-only、compiler/clippy/fmt/cross、外部8入口。fresh final/local deliverへ進む。

## 失敗の証跡
通常検証の失敗なし。意図した旧corrupt自動修復の負対照の生出力はt1-corrupt-negative.txt、完全復元後positiveとSHAも別添。初回通常pipelineと重なったため、source SHAを確認したt1-restored-*だけを受入証跡に採用。

## 未検証の穴
config/approval/launchとraw_jsonの残り、製品server/Vue/services/TUI/desktop、他OS/正式性能は親の未完了task。shared旧fixtureは他consumer整理後に削除する。
