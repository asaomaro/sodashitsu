# タスク: native拡張RPC

## 方針 / 順序
root直列。T1で結合したRequest/Reply/Controllerと全consumerをatomic置換、T2でproduction RPC入口/資料/親進捗、T3はtest/review/deliverで消化する。単独compileできない型変更を一時shimで分けず、旧共通moduleの物理削除とconfigは別workへ分ける。各task local commit、途中push無し。

## リスク / 留意点
packet/worker/accepted intentをownedValue化で早期dropしない。body/id/Error Debug非漏洩、unknown/duplicate/null/limits、notificationとbusiness/bad-line分類を保持。snapshot/featureはaggregate node/depth/byteのwrapper余白をclone前に検査。転送直前scope/epoch/revisionとowned closed公開identity、reason field置換を重要点検。旧feature/型aliasとRawJson/UTF16 normalize bridgeを作らない。

## テスト方針
native request/reply正負/整数Unicode/queue/counter/limit、controller lifecycle/承認/権限/所有/race/取消、nativePeer Rust/Node、全consumer compiler整合。T1重要taskcheck、T2 doc/test導線はcross。必要時fix-only負対照、scoped tests/clippy/fmt、committed外部native smoke、fresh finalと修正再review。旧原典oracle一致は受入にしない。

## タスク
- [x] T1: native RPC型と全consumerを直接置換する
      対象: protocol/src/json.rsのpure validate公開とtests/native_json.rs、extension-host Cargo/lib/request/reply、controller/model/ports/pump/runtime、tests requests/reply/controller_model/controller_runtime、examples request/input/json_boundary/controller_smoke、bin/fixture.rs、fixtures/process requests/json-boundary/controller peerとnative case（必要時新規）、scripts/smokeのfeature名同期、必要なCargo.lock / research A1–A8
      依存: なし
      AC: AC1, AC2, AC3
      点検: scope/所有/公開型/予算/転送のtaskcheck、native unit/controller/隔離peer/取消試験、local commit。全Rust consumerと必要なpeerを同時更新
- [ ] T2: production RPC入口と資料を同期する
      対象: extension-host/examples/rpc_smoke.rs（新規）とCargo宣言、scripts/smoke/.aidev/config.yml、docs/extensions-rpc.md（新規）/compat.md関連節、docs/migration/progress.md、native親tasks、現work証跡 / research A6–A8
      依存: T1
      AC: AC1, AC2, AC3, AC4
      点検: root旧RPC依存/consumer不在audit、fmt/clippy/workspace/release、cross、local commit
- [ ] T3: 外部smoke・fresh final・local着地（test/review/deliver工程）
      対象: 現work test-result/review/state/metrics、committed外部worktree
      依存: T2
      AC: AC1, AC2, AC3, AC4
      点検: production native全入口smoke、独立最終review/修正再review、次config/旧module削除へ継続
