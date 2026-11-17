# 子計画: current Rust/Node SDKとsemantic CLI

## 凍結scope / 順序
親04境界内でT1→T2→T3→T4→T5を直列実装する。root実装/一次照合、T1〜T4は公開protocol/CLIを触る重要taskcheck、全cross/fresh final/修正再review、各task local commit。T5はtest/reviewで消化し自前product差分を持たないためtaskcheck件数に含めない。通常Node>=24、音声Pythonや旧runtime readerには触れない。

## 検証方針
Rustはpure appsのAppCallからcurrent target/UUID/params予算を一元consumeし、SDK decoderでapp.callをgeneric unchecked eventのまま通さない。Nodeも同じ値/予算、exact bigint JSON/型を検査。実stdio作者例は共通の公開操作→表示更新→返答処理を持つ。CLIはlocal plugin管理とnetwork semanticを明示dispatchし、現在TLS/session・bounded JSON・raw schema/result_json・generated operation ID保持を確認する。負対照は単一保護/指定FAILED/実rebuild/bytes SHA exact復元、他edit/build/review無し。private fixture/portのみ、元repo/固定参照/実server不変更。親は本子の契約stdioやprivate HTTPを完成全結合の代用にしない。

## タスク
- [x] T1: Rust SDKのstrict AppCall DTOと実app作者例を接続する
  対象: research A7、crates/extension-sdk/src/{codec.rs,lib.rs}、Cargo.toml、examples/new app.rs、tests/new app_events.rs、crates/apps/src/{event,target}.rs
  依存: なし
  AC: AC1, AC4, AC5, AC6, AC7
  検証: decodeのcurrent app.call strict shape/UUID/対象/params予算、typed accessor/Debug非漏洩/u64。実stdio例のregister actual key/version、主displayとUUID view名、公開操作による共通表示更新とapp.result。契約peerと実process起動で確認しactual authority全結合は親へ残す。
- [x] T2: Node SDKの同型DTO/型と実app作者例を接続する
  対象: research A7、packages/extension-sdk/src/{wire.mjs,index.mjs,new app.mjs}、index.d.ts、examples/new app.mjs、tests/new app-events.test.mjs・types.test.mts、src/json.mjs参照
  依存: T1
  AC: AC1, AC4, AC5, AC6, AC7
  検証: strict current fields/full UUID/型/byte/depth/node、u64 bigintと返答/表示共通処理、DTO取得と型。実Node24/26契約、stdioプロセス終了/no credential/stdout NDJSONを確認。schemaをevalしない。
- [x] T3: semantic CLIのstrict入力とlocal/network dispatchを実装する
  対象: research A8、crates/sodactl/src/{main.rs,plugin.rs,client.rs,new operations.rs}、Cargo.toml、new operations/parse.rs・tests、crates/apps/src/{api,selectors}.rs
  依存: T2
  AC: AC4, AC5, AC6, AC7
  検証: plugin operations KEY target/optional instance、call KEY OP target --params JSON/optional --operation-id、operation UUIDの現在仕様。target一つ/正規prefix/未知・重複flag/params object64KiB/encoded input native JSON、known UUID生成保持、local package入口維持。parseは認可や現在一意性の証拠ではない。
- [x] T4: semantic CLIを実session/TLS/結果APIへ接続する
  対象: research A8、crates/sodactl/src/{client.rs,operations.rs,main.rs}、new operations/network.rs、tests/new plugin_operations.rs、tests/server_client.rs、scripts/smoke_sdk.py/smoke_node_sdk.pyの契約構造参照
  依存: T3
  AC: AC4, AC5, AC6, AC7
  検証: verified HTTPS/loopback HTTP/current session/no proxy/no redirects/retry、bounded response strict現在DTO/safe errors。call一回202/known readのみ、lost replyでもgenerated UUIDをJSON errorへ保持、別intent/複数対象/未公開拒否、u64 schema/result_json保存、no WS偽装。実private HTTP/TLS/切断・timeout契約で確認、actual SDK/API/CLI/GUI全結合は親へ残す。
- [ ] T5: 単独正式検証/手順/独立review後05へ引き継ぐ
  対象: T1〜T4、docs/{extension-sdk.md,node-extension-sdk.md,app-runtime.md}、test-result/review/walkthrough、committed外部scoped smoke、親進捗
  依存: T1, T2, T3, T4
  AC: AC1, AC4, AC5, AC6, AC7
  検証: test/reviewで消化。taskcheck/cross/fresh final/修正再review/selected negative/exact復元、外部起動確認/strict verify。未結合を親へ明記、05へ自動前進。恒久全smokeと新app入口は05準備後の親T6で実行する。
