# タスク: actual readonly inspection service

## 実装方針 / scope
親[tasks.md](../tasks.md) T2が凍結したactual auth/PJ/IO owner/HTTP/startstop slice。正典は親[design.md](../design.md)「インターフェース / データ構造」「所有・状態遷移」「エラー処理」、[architecture.md](../architecture.md) runtime各module。入力元は親[requirements.md](../requirements.md) AC1〜AC5/AC7、アンカーは親[research.md](../research.md) A3/A4/A7と02-runtime補足、quota詳細は親[decisions.md](../decisions.md) D7。01-coreはreview承認済み。Vue/CLI/operator/machine/架空grantを実装しない。再split無し。

## 作業順序と依存関係
bridge/非更新cleanup照合をactual既存fixtureで確かめ、Core producerを有限serviceへつなぎ、最後にactual HTTP/startup/shutdownと恒久smokeを閉じる。下の依存を正典とする。

## リスク / 留意点
CallerGrantとowner hashを混同せず、他runtimeや別callerを拒否する。PJ epochのABAと物理rootは別の検査。IO/parse/await/large dropをSource/records guardへ持ち込まない。source/records lock逆順無し。cancel/observer timeoutを実IO settlementと見なさずnamespace leaseとpermitを保持する。readonly cache退避は同ownerだけ、admission失敗は既存を保つ。idle cleanupでsessionを延命しない。rootが実装/一次sourceを確認、重要taskcheck/cross/fresh final/修正再review、task local commit/途中push無し。

## テスト方針
actual private AuthService/Source/StateFiles/fixture roots、実HTTP/current DTOだけ。実HOME/config/資格情報/稼働PTY/元repo/固定参照を不変更。important guardは一箇所変異→actual build→named FAILED→exact SHA復元、生出力を保持、変異中の別edit/build/review無し。pending/active/observer drop/期限/失効/Source変更/stop/owner故障と実namespace leaseをgateで観測し、assert失敗時もgateを解放する。子は単独unit/APIまで、served DOM/parent結合は未検証の穴へ。全体testを理由なく反復しない。

## タスク
- [ ] T1: actual caller/PJ bindingの内部bridgeと非更新owner照合を追加する
  対象: research A3/02-runtime補足、architecture runtime/files/inspection.rs（新）、files/scope.rs::binding/with_binding、caller.rs、auth/state.rs::verify_session、files/tests.rs::Fixture/関連auth tests
  依存: なし
  AC: AC1, AC4, AC5, AC7
  検証: actual session/same runtime/owner/current PJ/ABA・無関係publication、bridge非Deserialize、非更新cleanupのlogout/reset/期限。権限/状態なのでtaskcheck対象。
- [ ] T2: Coreに接続した有限cacheとowned readonly schedulerを実装する
  対象: research A3/A4/A7、architecture runtime/work/{mod,records,owner}.rs（新）、Core::Catalogue/inspect/read、persist::OperationPool/Context、files/owner.rsの所有原則、Clients/StateFiles/Source
  依存: T1
  AC: AC1, AC2, AC3, AC4, AC5, AC7
  検証: actual auth/Core/privateFS、TTL/owner/row/byte/count/同owner退避・他owner保持、one active/queue/期限/取消/Source ABA/observer abort/namespace lease/実settlement/fault/stop、書込Document quota非消費。所有/保持/安全/protocolなのでtaskcheck対象。
- [ ] T3: actual HTTP/必須startup/shutdown/恒久smokeを接続する
  対象: research A4/02-runtime補足、architecture Shared/startstop/http、runtime/mod.rs::Server::start/Shared、transport.rs::run、http.rs::admit/router、http/work.rs/tests（新）、Cargo.toml/lock、scripts/smoke/専用private binary smoke（新）、.aidev/config.yml
  依存: T2
  AC: AC1, AC2, AC3, AC4, AC5, AC7
  検証: private trusted rootsのactual server/cookie/current inspect/read、unknown/duplicate/shape/method/body/Host/Origin/auth/固定error/no-secret、停止のactual IO join、通常restart後old catalogue不採用、新規token/ID捏造無し、committed独立targetのCore/provider/HTTP/binary恒久smoke。実外部表面/状態なのでtaskcheck対象。served Vueは03/親へ残す。
