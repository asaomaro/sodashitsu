# 検証: native artifact cleanup

## T1
- Node output boundary/CLI 2試験成功。参照root/descendant/symlink/newancestor拒否、参照外許可/書込みなし、unsafe/existing/collision拒否を確認。
- rootが固定参照のHEAD/clean/3file実hashを確認し、performance側へ最小source identityを作成。旧oracle/case/parser期待値は移さない。
- generator実行成功、6isolated child（Node profile6/11×empty/history/rich）各exit0/schema2/history0/5000/firstLine確認。旧Node一致受入や正式性能比較ではない。参照tracked cleanのまま。
- Python performance runner13試験成功。Node syntax/diff check成功。T1独立点検ゼロ。
- 包括削除/外部smoke/fresh finalと正式製品/OS/性能は未完了。

## T2
- 旧tools/compat26file、fixtures/contracts4file、旧frame/line oracle2file、未使用xterm Params notice、廃止台帳docの34fileを物理削除。native拡張host資料はextensions-host.mdへ直接rename、旧aliasなし。削除前hash/byte一覧をt2-deleted-artifacts.jsonへ記録。
- current crates/scripts/tools/docs/README/AGENTSの旧パス参照ゼロ。全workspace/all-features/all-targets compile/fmt、Node guard2/Python runner13成功。
- 削除後にも/tmpへreference generatorを新規実行しchild(empty)exit0。T1で両profile×3scenarioを実起動済み。
- 元VTE/alacritty license/manifests、Git/.aidev歴史、測定rawを保持。通常native35試験/Cell/Rowは実装不変更のため繰返さず、外部production smokeで結合確認する。

- cross R1 should2（current資料の後続表記と旧計画停止案内）を同期、R2ゼロ。不要な空directoryも撤去。

## 起動確認（committed外部worktree）
cf2544a、/tmp/soda-native-clean-artifact-external-htl6xyi2/worktree、shared target。14入口すべて成功、root config exact bytes復元/SHA256前後一致9dc24940200a8d87e5a0d7846fde151bf333479c227c118676e43cd856b03575。

```text
smoke: 20261115-native-artifact-cleanup
$ cd /tmp/soda-native-clean-artifact-external-htl6xyi2/worktree && ./scripts/smoke --auth
native auth smoke: pass (production auth, fresh/login/cookie/save/restart/reset/logout)
$ cd /tmp/soda-native-clean-artifact-external-htl6xyi2/worktree && ./scripts/smoke --session
native session smoke: pass (fresh UUID/workspace/panes/split/group/focus/roundtrip/invalid-reference)
$ cd /tmp/soda-native-clean-artifact-external-htl6xyi2/worktree && ./scripts/smoke --frames
native frame smoke: pass (file/hex, raw bytes, UUID/Unicode/BOM/errors; 15 invocations)
$ cd /tmp/soda-native-clean-artifact-external-htl6xyi2/worktree && ./scripts/smoke --lines
native line smoke: pass (CRLF/BOM/invalid/partial/overflow/recovery; 7 invocations)
$ cd /tmp/soda-native-clean-artifact-external-htl6xyi2/worktree && ./scripts/smoke --streams
native streams smoke: pass (UTF8/CRLF/BOM/chunk/overflow/recovery/logs/sanitize/EOF)
$ cd /tmp/soda-native-clean-artifact-external-htl6xyi2/worktree && ./scripts/smoke --json
native JSON smoke: pass (standard Value/UTF8/integer/f64/roundtrip/duplicate/node/output limits)
$ cd /tmp/soda-native-clean-artifact-external-htl6xyi2/worktree && ./scripts/smoke --rpc
native RPC smoke: pass (owned values/integer/Unicode/reply/notification/queue/limits/reset/stop)
$ cd /tmp/soda-native-clean-artifact-external-htl6xyi2/worktree && ./scripts/smoke --state
native extension state smoke: pass (current schema/keys/roundtrip/enable/retention/strict reject)
$ cd /tmp/soda-native-clean-artifact-external-htl6xyi2/worktree && ./scripts/smoke --registration
native registration smoke: pass (Node/native argv/main-view/views/permissions/defaults/roundtrip/strict reject)
$ cd /tmp/soda-native-clean-artifact-external-htl6xyi2/worktree && ./scripts/smoke --trust
native trust smoke: pass (fingerprint/scope/key/approve/deny/previous/roundtrip/revoke/current schema)
$ cd /tmp/soda-native-clean-artifact-external-htl6xyi2/worktree && ./scripts/smoke --config
config smoke: user/project/root/digest/approve/deny/revoke/disabled/reload/future preservation passed; no extension executed
$ cd /tmp/soda-native-clean-artifact-external-htl6xyi2/worktree && ./scripts/smoke --controller
controller smoke: 2 explicit runtimes; hello, panes, features, errors, restart, screen-only disable and shutdown passed
$ cd /tmp/soda-native-clean-artifact-external-htl6xyi2/worktree && ./scripts/smoke --launch
launch smoke: native, Node PATH resolution and explicit_shell shell; environment, argv, NDJSON and EOF passed
launch smoke: native, Node PATH resolution and explicit_shell shell; environment, argv, NDJSON and EOF passed
explicit custom runtime executed: True
$ cd /tmp/soda-native-clean-artifact-external-htl6xyi2/worktree && ./scripts/smoke --terminal
native terminal smoke: Unicode, buffers/history, checkpoint/reset, owner/replica, complete strings, typed hints, real metrics/status and erase; finite session only
smoke: pass (exit 0, 14 本)
```

## AC判定
- AC1 pass: 未使用34file物理削除、host資料direct rename、active旧パス依存ゼロ、全consumer compile。
- AC2 pass: guard/CLI正負2試験、runner13試験、root source実hash/head/clean、6child+削除後generator起動。通常native Cell/Row/35試験の実装不変更。
- AC3: static/外部14smoke成功、fresh final実施予定。親T3はその後に閉じる。

## 失敗の証跡
このleafの実行検証では失敗なし。cross2文書指摘は修正前report後同期/R2ゼロ。

## 未検証の穴
実server/PTY/Vue/TUI/desktop/media/他OS/正式性能は親後続。旧比較のraw/Git/.aidev歴史は保持するがcurrent受入として使わない。

最終判定: AC1–3 pass。fresh finalゼロ/外部14入口成功。親T3完了、次N1開始。正式製品/OS/性能の未検証穴は親で継続。
