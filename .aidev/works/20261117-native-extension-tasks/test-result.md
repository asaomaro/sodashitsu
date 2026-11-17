# 統合テスト結果: native extension tasks

## 実行したもの
子3本の受入済み単独検証を再利用し、全子review完了後のcommitted 73ce218を外部worktree/独立targetでpass。親で理由のないfull suite二重実行はしない。恒久--tasks（Core/runtime/owner/両SDK/actual作者/served Vue/static Escape）とproduction --server（HTTP/WS/TLS/current state/normal restart）を対象とする。実モデル/実資格情報は使用しない。

家族全体のcurrent unique unionは804: Core105（tasks29/artifacts36/domain40）＋server247＋RustSDK49＋NodeSDK64＋actual作者10＋Web308＋browser21。Core29は02/03にも含まれるが一度だけ数える。外部release/filtered/復元後/Node別version/各child承認件数を単純加算しない。負対照71は01の14＋02の26＋03の31、無効compile/timeout/cancelledは除外。rawとSHA/exact復元は各子test-resultとnegative.jsonを参照。

## 受け入れ基準ごとの判定（結合証拠）
|AC|producerとconsumerを結ぶ証拠|
|---|---|
|AC1|02 actual Controller/Authority/Source/current main・view/ABA/features/NDJSON、03 actual両SDK/同session WS grant/served Vueの許可有無。fake owner/grantで成功を作らない。|
|AC2|01 SelectedFile/pinned FD/identity/UTF8/64KiB/FIFO/symlink/ownedIO、02 sameproject guard→actual spawn closure、03 prepare後file変更でもsnapshotがliteral argvになる実観測。|
|AC3|02 Source epoch/許可往復/stop/cancel/save/commit/lease/worker-loss、03 late input/display/current face/cancel timeout/closeと通常restart無再送。commit前後の規則を消費側が取り違えない。|
|AC4|02 finite journal/ready ID/duplicate・競合/expiry/unknown、両SDK strict status/knownID/unsupported/単送信、実作者start-loss/cancel-loss/manualstatus。startedをLLM完了と表示しない。|
|AC5|01 fixed5kind direct argv/bounds、02 IO/queue/records/time/save effect/owner/PTY/drain、03 private PATH fakeCLIでactual argv/cwd/TTY/秘密env無し、保存した通常shellと同UUID restart。|
|AC6|03 actual Rust/Node authors→native Entry/Controller/Authority→Hub/保存/PTY→served Vue、mainとnonband viewを明示的に操作する4case。alternate実行場所や未告知methodへのfallback無し。|
|AC7|各task/cross/fresh final、71有効負対照/exact復元、committed独立target恒久smoke。親cross/fresh finalはこの後確定する。|
|AC-I1|両実作者のnative label/select/input/buttons、prepare確認・knownID、collapse/expandとview削除後mainのcurrent instance。|
|AC-I2|準備だけ/確認前取消はprocess無し、明示Start一回、unknownは手動status、取消未確定ReadyでもStart抑止/明示再取消。|
|AC-I3|実native selectの矢印/Enter確定、Tab/Enter/Space、trusted非composition Escape→current head、synthetic Escape非退出とclose cleanup。|
|AC-I4|01 pure背景plan/02 actual save/publish focus不変、03無関係pane通知非render・actual HTTP遅延解放後focus維持・new pane非autofocus。|
|AC-I5|実browser自身の送信frameでkey/wheel/pasteが既存PTYへ漏れず、共有frame13/既存app2/artifact2も通過。|

## 子の未結合穴の照合
01の実Authority/Hub/保存/PTY穴は02実Controller/StateFiles/Hub/native ownerと03の実NDJSON/browserで閉じる。02の作者・SDK/current GUI/native key/wheel/paste/focus穴は03のactual author10と実browser4/関連frameで閉じる。03の親統合判定は本親のcommitted後結合smoke/cross/fresh finalで判定する。scope内の未結合を契約mock成功で代替しない。

root読解: runtime/tasks/targets.rsのactual Authority→Source.with_current→records順、start.rsのmetadata tokenとpayload所有、runtime/panes/task_jobs.rsの未起動save/publication→Slot::new→resources wait→current commit→owned activateを照合。通常startのlaunch-before-save経路を使わず、client取消でblocking ownershipを落とさない。RustのCore DTO再exportとNodeの同じstrict有限値、作者のsticky取消/once/generationと手動lookupがproducerのunknown/nonrollbackを維持する。

## 失敗の証跡
親正式統合実行では失敗無し（exit0）。子の失敗/修正前負対照/無効試行を各test-result/rawへ保持し、成功logで上書きしない。子03のselect未確定test前提と静的Escape product欠落、取消未確定Startは修正/独立再点検済み。

## 起動確認（smoke）
正式親testとしてcommitted73ce218で--tasks/--serverともpass。外部tracked clean、config SHA 5770e788ec3217284d1c9d5171e34e389d62c80176862f79034f590db8ce555fにbyte完全復元。head/target/clean/raw SHAはexternal-env.json。家族current804 unique passed/0failed/0skipped。smoke110のproducer/consumer再検証を804へ重複加算しない。HTTP/WS/TLS入口はsmokeとして別記。

```text
smoke: 20261117-native-extension-tasks
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && ./scripts/smoke --tasks

running 17 tests
.................
test result: ok. 17 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 5.01s


running 12 tests
............
test result: ok. 12 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s


running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s


running 40 tests
........................................
test result: ok. 40 passed; 0 failed; 0 ignored; 0 measured; 207 filtered out; finished in 25.29s


running 6 tests
......
test result: ok. 6 passed; 0 failed; 0 ignored; 0 measured; 241 filtered out; finished in 0.23s


running 9 tests
.........
test result: ok. 9 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.11s

✔ task helpers use exact five current methods and immutable results (11.976302ms)
✔ prepare uses a bounded snapshot while caller changes its input (1.874016ms)
✔ invalid task inputs accessors proxies and excessive budgets never reach transport (4.110796ms)
✔ prepare rejects mismatched selected kind and task file replies (2.020727ms)
✔ known ID helpers reject a valid status belonging to another task (2.389847ms)
✔ status boundary enforces current nullability states cancel and save effects (6.66103ms)
✔ kinds accepts only the fixed ordered boolean entries (1.787039ms)
✔ unadvertised task method is rejected before transport (1.175152ms)
✔ accepted escaped path fits the larger status envelope (6.152797ms)
✔ sent timeout and abort remain unknown without automatic start replay (184.617381ms)
✔ host business error passes through with redacted diagnostics and no retry (1.88547ms)
ℹ tests 11
ℹ suites 0
ℹ pass 11
ℹ fail 0
ℹ cancelled 0
ℹ skipped 0
ℹ todo 0
ℹ duration_ms 292.86246
task example Rust flow: pass
task example Rust late: pass
task example Rust loss: pass
task example Rust cancel-loss: pass
task example Rust unavailable: pass
task example Node flow: pass
task example Node late: pass
task example Node loss: pass
task example Node cancel-loss: pass
task example Node unavailable: pass

Running 4 tests using 1 worker

(node:2211795) Warning: The 'NO_COLOR' env is ignored due to the 'FORCE_COLOR' env being set.
(Use `node --trace-warnings ...` to show where the warning was created)


[1/4] tests/tasks-integration.spec.ts:59:44 › actual Rust task view and main prepare confirm cancel spawn and preserve terminal focus
[2/4] tests/tasks-integration.spec.ts:59:44 › actual Node task view and main prepare confirm cancel spawn and preserve terminal focus
[3/4] tests/tasks-integration.spec.ts:79:44 › actual Rust task author without permission stays unavailable and creates no work
[4/4] tests/tasks-integration.spec.ts:79:44 › actual Node task author without permission stays unavailable and creates no work
  4 passed (56.9s)

Running 1 test using 1 worker

(node:2213741) Warning: The 'NO_COLOR' env is ignored due to the 'FORCE_COLOR' env being set.
(Use `node --trace-warnings ...` to show where the warning was created)


[1/1] tests/display-frame.spec.ts:231:1 › static trusted Escape returns to its current head while synthetic Escape stays inside
  1 passed (1.3s)
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && ./scripts/smoke --server
native process smoke: serve/ready, CLI+HTTP+WebSocket login/session/state/logout/revocation, no-proxy, private current state, normal restart, offline rotation, duplicate ownership, SIGTERM, crash/restart, invalid nonoverwrite and LAN rejection: pass
native TLS process smoke passed: HTTPS/WSS, trust/hostname, Secure, CLI, revocation, bounded files, restart, stop, non-overwrite, authenticated native workspace/PTY lifecycle
smoke: pass (exit 0, 2 本)
```

## 未検証の穴（skip / 環境不足）
本familyはLinuxのserver側新規task依頼であり、実CLIログイン/model準備/LLM作業完了を保証しない。実CLI help/argvの一次照合は親research参照。private fake CLIでOS spawnを検証したことを実モデル試験と混同しない。他OS/実機IME全般/正式PSS・RSS・CPU・配布・updateは上位T11へ残す。operator/task.prompt/desktop routingはT7残、workspace/agent/remote/CLI/TUI/desktop/media/残VueなどT8〜T13も未完了。初回移行/旧format/compatibility codeは追加しない。

## 最終統合判定
全12AC pass。親cross R1/統合fresh final R1とも指摘0、全子review済み。子未結合穴は本family scope内で閉じ、上位のoperator/task.prompt/desktop・T8〜T13・他OS/正式性能を未完了のまま引き継ぐ。
