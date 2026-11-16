# 子計画: strict app values / typed host contract

## 凍結scope / 順序
親01-contractのscopeだけをT1→T2→T3→T4へ分解し、再分割しない。現在domain新shape/Hub/実App Broker/認証API/SDK/CLI/Vueは後続。root実装/一次照合、重要4taskを独立taskcheckしlocal commit、全cross/fresh final/修正再reviewを省かない。T5は確認のみ（D1）。

## テスト方針
pure crateのstrict bytes/shape/UTF8/重複/UUID/値・encoded予算/精度/redacted Debugを検査し、hostのadmitted宣言とqueue→最終guard/Full/once enqueue/失効をtrusted試験Ports/実processで確認する。単独provider fixtureをactual app/grant/GUI完成と呼ばない。既存display owner path/hello予算/PTYやunresponsiveのregressionは関連host suiteで確認。負対照は1保護/指定FAILED/実build/exact復元、他edit/build/reviewと並行しない。child scoped external起動確認と最後の独立reviewを行うが、親の全22+新smoke/実全結合を二重実行しない。

## タスク
- [x] T1: current登録/作者返答のstrict pure値と予算を作る
  対象: parent research A3/A7、Cargo.toml/Cargo.lock/new crates/apps/{Cargo.toml,src/{lib.rs,limits.rs,types.rs,commands.rs},tests/values.rs}、protocol/src/json.rsとdisplay/src/types.rsを規範参照
  依存: なし
  AC: AC4, AC5, AC6, AC7
  検証: canonical nonnil UUID/生成、登録operations最大32・name/説明/opaque schema各16KiB/合計64KiB/登録128KiB/8depth/4096node、重複name/unknown field拒否、app.result call_id/ok/排他的result-error・256KiB/16depth/16384node。標準Value/u64とprivate fields/debug漏洩をpure試験。未検証Serde直接構築を公開しない。
- [x] T2: immutable AppCall target/envelopeを定義する
  対象: research A3、new crates/apps/src/{target.rs,event.rs}とtests/calls.rs、host/controller/ports.rs::OwnedEvent/ScopeMetaの現在型を参照
  依存: T1
  AC: AC1, AC4, AC5, AC6, AC7
  検証: workspace/tab/pane/instance/run/operation登録版UUIDとbounded key/操作名/64KiB paramsの現在strict envelope、u64保持/型のimmutable性/redacted Debug、unknown/malformed/oversize拒否。target parseをAuthority/permissionと呼ばない。
- [x] T3: admitted runへ現在main/view宣言を固定する
  対象: research A3/F6/F8、extension-host/src/controller/ports.rs::{RunContext,Features}・runtime.rs::admit箇所、registration/{mod.rs,wire.rs} getters、関連host fixture/tests
  依存: T2
  AC: AC1, AC2, AC4, AC6, AC7
  検証: 実admitted Desiredのmain/view/digestだけをimmutable contextへ保持、未承認候補との混合無し・上限32run/既存8event予算維持、通常NoServices/display featuresはapp未提供を広告しない。scope/key/root/Debugの現在境界を保つ。
- [x] T4: typed AppCall owned eventと最終send hookを接続する
  対象: research A3/F9、extension-host/src/controller/{ports.rs::OwnedEvent,pump.rs::ScopeMeta/send_front,runtime.rs::ControllerLink/owned event queue}、実host tests
  依存: T3
  AC: AC2, AC4, AC5, AC6, AC7
  検証: Display/App targetを型で区別し既存display action/closedを保持。Registryのcurrent run/paneと新hookで最終同期照合、各試行closure一回/Full同event再試行/成功enqueue一回、stale/stop/discard/weak link/dropの所有。未提供hookは拒否。実App Broker/Doc instance照合は03に残す。
- [x] T6: outbox容量退避/投入失敗でAppCallの未送信IDを通知する
  対象: cross R1、extension-host/src/flow/outbox.rs::enqueue_tagged、controller/pump.rsの全outbox投入/失効reply経路とscope_send_tests
  依存: T4
  AC: AC4, AC5, AC6, AC7
  検証: 実既存Droppable退避/Required満杯拒否を現在pumpの投入経路で起こし変更前named FAILEDを保存。evicted/replaced/rejected metadataを所有付きで即観測しAppCallの固定ID/targetだけをguard外で未送信通知、成功ackでは通知しない。observerの無限蓄積/RegistryやMailbox lock内callbackを作らない。全投入経路を同じhelperへ接続し、単独negative/exact復元/taskcheck/local commit/cross R2で閉じる。
- [ ] T5: contract producerの正式検証/独立review/次子引継ぎを完了する
  対象: T1〜T4、test-result/review/walkthrough、committed外部scoped smokeと親進捗
  依存: T1, T2, T3, T4, T6
  AC: AC1, AC2, AC4, AC5, AC6, AC7
  検証: test/reviewで消化。scoped pure/host/static/negative/cross/fresh finalと修正再review/strict verify、未結合穴を02/03/04/05/親へ対応付ける。review承認後02へ自動前進する。
