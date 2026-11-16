# 親計画: native app binding / semantic operation family

## 分割判定 / 凍結した境界
高結合・数十fileを超えるためsubtaskへ分割する（D3）。単独で製品利用が完結しないproducer/consumerを共同検証し、01-contract→02-domain→03-runtime→04-sdk-cli→05-uiの順に進む。root実装/一次照合、重要state/protocol/permission/focus taskcheck、全cross/fresh finalと修正再review、taskごとlocal commit。途中push無し。親coding無し。

1. 01-contract: new crates/appsのstrict operation/target/value/limitとhost admitted宣言/typed AppCall OwnedEvent/最終send接点。current app featureをまだ広告せず、未接続providerは拒否する。domainの新binding/Hub/API/GUIは担当しない。
2. 02-domain: current PaneContent/project_dir/UUID viewのdomain型/純粋計画、Hubのterminalだけの所有・通常保存actual report・Source revision/project/metadata、既存server/CLI/Vue DTOとfixtureの機械的追従。新app public router/selectorを担当せず、未提供の主内容をterminalで隠さない。
3. 03-runtime: App Broker/real contexts/現在宣言catalog、構成admission/Hub保存とtyped event最終配送/結果/journal/期限/停止、認証API/実session grant/real UI ConnectionGrant、ScreenPorts routerを所有。02の現在domainを使い別apps台帳を作らない。完成Vue/CLIは後続。
4. 04-sdk-cli: strict AppCall DTO・実Rust/Node例/現在SDK手順と共通処理、network plugin operations/call/known-ID read・prefix/JSON/TLS/safe error、SDK/CLIの単独契約。実GUIと全actor/API/CLI結合は親へ残す。
5. 05-ui: AppClient state/accepted操作owner、main app/追加ViewHostと7固定配置、selector/project/確認/結果/focusと既存入力所有、current docs・親の実SDK/API/CLI/Vue結合試験/恒久smoke入口準備。子で全結合を受入済みにしない。

## 検証方針 / リスク
pure DTO/値と現在domain、実所有IO/Hub/Source/current Authority/pump/slow peer/known result、実DOM/focusは各子でscopedに確認。prototype旧shape/old reader/互換defaultsを作らず、current型を正としてfixtureを更新する。fixtureが新kindで破綻したことを製品のfallbackで隠さない。

親は実Rust/Node SDK/native current grant/API・実sodactl・served Vue/opaque authorを通す。app/view作成・一意target/公開操作・早い/遅い結果・登録置換・取消/停止/失効・通常保存再起動・無PTY・全配置/狭幅/keyboardと既存全browser/恒久全smokeをcommitted独立targetで検証する。負対照は一保護/実build/指定FAILED/exact source/必要dist復元、他edit/build/reviewを重ねない。

新app入口を恒久smokeへ含め、全体を理由なく二度流さない。子の意図的未結合穴は親testで閉じる。親T6は確認/着地だけなのでcoding/check件数へ数えない。上位T7等をこの家族完了で完了扱いしない。

## タスク
- [x] T1: strict app値/typed host契約producerを子reviewまで受け入れる
  対象: research A3/A7、new crates/apps、controller ports/pump/runtimeのadmitted宣言とtyped AppCall最終配送hook、01-contract
  依存: なし
  AC: AC1, AC4, AC5, AC6, AC7
  検証: 値/予算/redacted Debug/UUID/同型、per-attempt guardとFull retry/no duplicate、未提供provider拒否。real App Broker/現domainとの結合は親。
- [x] T2: current domain/Hub/Sourceのapp状態producerを子reviewまで受け入れる
  対象: research A1/A2/A9、domain/normal storage/Hub/Source revisionと既存wire consumer・fixture、02-domain
  依存: T1
  AC: AC1, AC2, AC3, AC5, AC6, AC7, AC-I5
  検証: current kind/project/view/純粋plan/ID、terminalだけspawn/回収、owned保存actual effect、同期publication/metadataと無PTY/normal restore、現在baseline/型更新。public App API/完成GUIは後続。
- [x] T3: 実app runtime/router/認証APIを子reviewまで受け入れる
  対象: research A3〜A6、App Broker/ScreenPorts/Hub admission/known journal/current grant/API/owned event、03-runtime
  依存: T2
  AC: AC1, AC2, AC3, AC4, AC5, AC6, AC7, AC-I2
  検証: actual scope/decl/version/instance/保存、queue→actual send→作者result/登録版/早い返答/失効、caller取消/期限/cleanup/no replay、有界resultと個別拒否/停止。SDK/CLI/Vue全結合は親へ残す。
- [x] T4: 現在Rust/Node SDKと実CLI consumerを子reviewまで受け入れる
  対象: research A7/A8、current SDK codec/examples、sodactl local/network dispatch/TLS/JSON/prefix/known read、04-sdk-cli
  依存: T3
  AC: AC1, AC4, AC5, AC6, AC7
  検証: current AppCall DTO/不正形拒否、実stdio Rust/Nodeの登録/key/表示/共通操作/返答、実CLI解析/network lost reply/knownID/no auto mutationとu64精度。parentがactual authority/全API/served Vueを受入。
- [ ] T5: 現在Vue app/view consumerと親結合入口を子reviewまで受け入れる
  対象: research A9/A10、AppClient/owner/selector/project/main/追加view固定配置、docs/SDKガイド/実結合test/恒久smoke、05-ui
  依存: T4
  AC: AC1, AC2, AC3, AC4, AC5, AC6, AC7, AC-I1, AC-I2, AC-I3, AC-I4, AC-I5
  検証: current actual DisplayClient/FrameHostの単独consume/owner・一mount・省resource、dialog/current確認/late focus/no replay/keyboard/no input leak/狭幅7配置、親が実SDK/native grant/API/CLI/servedVueを検証する入口を準備。
- [ ] T6: 親の全結合/独立review/local deliverと次サービス継続を完了する
  対象: requirements12AC・全子未結合、current API/CLI/servedVue/実Rust-Node、committed外部全smoke・親test-result/review/walkthrough/progress
  依存: T1, T2, T3, T4, T5
  AC: AC1, AC2, AC3, AC4, AC5, AC6, AC7, AC-I1, AC-I2, AC-I3, AC-I4, AC-I5
  検証: test/review/deliverで消化、親codingを作らない。actual producer-consumer全結合と全AC/全回帰/必要負対照/親cross/fresh final/修正再review/strict verify・local commit後も残artifact/task/desktop/上位移行へ自律継続する。

親T6結合補足（D4）: control.rs/semantic.rsはqueue受付後にCallerGrant付きJournal.getを再検査する。受付後の失効とHTTP失敗を入力に、CLI/UIがstatus codeだけでeffect:noneを推定しないこと、既知ID/実effect/不明/no replayを実runtimeと照合する。04の分類に修正が必要なら該当子codingへ正式に差し戻し、親受入まで未解決にしない。
