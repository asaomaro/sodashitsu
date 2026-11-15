# 検証結果

## T1
native JSON9/frames5/requests6/reply5=25試験成功。旧oracle実行なし。全consumer workspace all-feature all-target check成功。生出力t1-native-*-tests.txt/t1-workspace-check.txt。root audit t1-audit.txtで旧module/feature/ryu/fixtureの現行consumer不在とCargo metadataを確認、lock差分は不要ryu packageと依存edgeだけ。

## T2
protocol/host all-feature all-target clippy -D warningsとcargo fmt -- --check成功。t2-clippy.txt/t2-fmt.txt。新規入口はなく既存7native production smokeを再利用する。

## 起動確認（smoke）
committed31a2312の外部detached worktree、config完全bytes復元。external-smoke-env.json。

```text
smoke: 20261115-native-json-legacy-removal
$ cd /tmp/soda-native-json-removal-external-ypmvwy8k/worktree && ./scripts/smoke --auth
native auth smoke: pass (production auth, fresh/login/cookie/save/restart/reset/logout)
$ cd /tmp/soda-native-json-removal-external-ypmvwy8k/worktree && ./scripts/smoke --session
native session smoke: pass (fresh UUID/workspace/panes/split/group/focus/roundtrip/invalid-reference)
$ cd /tmp/soda-native-json-removal-external-ypmvwy8k/worktree && ./scripts/smoke --frames
native frame smoke: pass (file/hex, raw bytes, UUID/Unicode/BOM/errors; 15 invocations)
$ cd /tmp/soda-native-json-removal-external-ypmvwy8k/worktree && ./scripts/smoke --lines
native line smoke: pass (CRLF/BOM/invalid/partial/overflow/recovery; 7 invocations)
$ cd /tmp/soda-native-json-removal-external-ypmvwy8k/worktree && ./scripts/smoke --streams
native streams smoke: pass (UTF8/CRLF/BOM/chunk/overflow/recovery/logs/sanitize/EOF)
$ cd /tmp/soda-native-json-removal-external-ypmvwy8k/worktree && ./scripts/smoke --json
native JSON smoke: pass (standard Value/UTF8/integer/f64/roundtrip/duplicate/node/output limits)
$ cd /tmp/soda-native-json-removal-external-ypmvwy8k/worktree && ./scripts/smoke --rpc
native RPC smoke: pass (owned values/integer/Unicode/reply/notification/queue/limits/reset/stop)
smoke: pass (exit 0, 7 本)
```

## 受け入れ基準ごとの判定
- AC1: pass — module/feature/依存/専用oracle削除と全consumer root audit。
- AC2: pass — native25試験/static/cross/外部7入口smoke。fresh final/local deliverへ進む。

## 失敗の証跡
このworkの通常検証で失敗なし。削除のみで回帰修正や負対照の対象なし。

## 未検証の穴
raw_json/config/承認/状態/起動の旧処理は後続。製品server/Vue/services/TUI/desktop/他OS/正式性能は親未完了。旧oracleは未実行でありnative受入から撤去した。
