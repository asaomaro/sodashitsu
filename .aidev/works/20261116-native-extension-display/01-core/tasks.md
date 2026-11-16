# 子タスク: 表示coreと現在host接点producer

## 実装方針 / 順序
親tasksの01-core境界を継承する。scopeは再決定しない。新pure display crateの検査済みwire/limits→model lifecycle→rate/send/action→host弱いlink/binding→現在OwnedEvent/delivery callbackの順に実装する。rootが直列で進め、各重要taskを独立点検してlocal commitする。途中push/PRはしない。

## リスク / 留意点
本文Arc/typed identityと容量・rateの寿命を明確にし、private fieldをDeserialize/公開constructorで迂回しない。ownerは実run32枠でcloseしてもrateをresetしない。新hostの弱いlinkは本Controllerと同じ判定を使い、strong cycle/固定true provider/旧reader/旧event fallbackを作らない。新期待Workspace guardはRegistryの一つのlock内でpane/scope/allow/bindingを照合する。guard中のawait/再入callbackを禁止する。

## テスト方針
本子はpure wire/model/時刻・UUID/予算/rate/TTL/policyとhost単独の実Registry/weak link/mailboxの契約まで検証する。real serverのHub publication/Broker/preferences/HTTP/WS/実screen/実Rust-Node/served Vueの結合は後続子と親へ残す。hostのaction callbackはcurrent targetを持つ独立fixtureで正の配送も確認し、常時拒否で負試験を空振りさせない。body/題/dataはDebugへ含めない。境界/保護の負対照は一箇所ずつ実rebuild/指定FAILED/raw/exact復元し、その間は他edit/build/reviewを止める。

T1〜T5は公開schema/状態/権限/所有/プロトコルなのでtaskcheck対象。T6はtest/review工程で消化する自前product差分なしの確認で、個別taskcheckを数えない。cross/fresh finalと修正再reviewは別途実施する。

## タスク
- [x] T1: pure display crateと検査済みwire/identity/limitsを追加する
  対象: 親research A1、architecture producer、新crates/display/Cargo.toml・src/lib.rs/types.rs/wire.rs/limits.rs、workspace Cargo.toml/Cargo.lock、新wire単独tests
  依存: なし
  AC: AC1, AC2, AC6, AC7
  検証: canonical nonnil UUID・strict現在形状/unknown/duplicate/UTF8・kind/format/name/title/size/TTL・send/actionのbyte/node/depth、private validation/Debug非漏洩。pure cargo test/check/clippy/fmtと重要taskcheck。未実装Model/serverを成功stubにしない。
- [ ] T2: owner付きModelの面と容量・TTL・policy回収を実装する
  対象: T1 crateの検査済み型/limits、新src/model.rs、model lifecycle/capacity/TTLの単独tests
  依存: T1
  AC: AC1, AC2, AC5, AC6, AC7
  検証: 新id/更新version/別owner同名拒否・非破壊失敗、owner/pane/global数とbytes、monotonic TTL/UTC metadata、close_owner/pane/policy_offとArc snapshotの限定保持。既定script無効/owner許可、重要taskcheck。
- [ ] T3: run寿命のrateとcurrent send/actionのpure契約を完成する
  対象: T1/T2のModel/Command、新src/rate.rsとdata/action/rate単独tests
  依存: T2
  AC: AC1, AC2, AC5, AC6, AC7
  検証: owner最大32/停止回収・close/setでrate reset不可、set/byte/send tokenと境界/overflow、Target version/policy/ownerと有界send/actionの検査、失敗時の容量保全。実transportやrenderer数を偽らずpure準備結果を返す。重要taskcheck。
- [ ] T4: weak ControllerLinkと期待Workspaceの同期guardを追加する
  対象: 親research A1、host/controller/runtime.rs::Controller/Shared/publish_snapshot/owned_event、model.rs::Authority/Registry、hostのlink/binding単独tests
  依存: T3
  AC: AC2, AC5, AC6, AC7
  検証: 本体と同じ判定・停止/解放後拒否・strong cycle無し、現在pane/scope/allow/期待id-cwd-project_dirの単一lock検査とcallback非実行。Hub実同期は後続02/親へ残す。重要taskcheck。
- [ ] T5: 現在display event/delivery guardとlimitsをhostへ結ぶ
  対象: 親research A1、host Cargo.toml(controller optional display依存)、controller/ports.rs::Features/NoServices/OwnedEvent、pump.rs::ScopeMeta/send_front、controller_runtime/scope_send単独tests
  依存: T4
  AC: AC1, AC2, AC5, AC6, AC7
  検証: displayId/version必須の現在eventとsafe閉鎖再構成、action guard既定拒否・実current fixtureの正配送/版/policy/scope失効、transport受付closure最大一回/full/stale/closed。共有limits/未実装機能非広告とregistration-only minimal build。重要taskcheck。
- [ ] T6: producerのformal test/cross/fresh reviewとconsumerへの引継ぎを記録する
  対象: 子test-result/review・T1〜T5のscoped証跡/committed外部producer smoke・親進捗
  依存: T1, T2, T3, T4, T5
  AC: AC1, AC2, AC5, AC6, AC7
  検証: test/reviewで消化。pure/単独host/static/外部起動確認とfresh final、未結合のactual server/renderer/画面を明記し、子review後02へ自律継続する。
