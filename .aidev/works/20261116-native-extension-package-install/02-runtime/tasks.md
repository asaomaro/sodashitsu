# タスク: 現在パッケージの管理と実起動検証consumer

## 実装方針 / 作業順序
親tasksの02-runtime境界を継承する。01-installはreview済み97bf060、producerのpublic verify_in/managed Store/Entry binding/同Context CASと175 unique・外部package smokeが前提。scope再決定・再分割はしない。rootが直列実装し、重要taskごとの独立点検後にlocal commitする。途中push/PRなし。

管理Store→CLI→実server resolverの順に接続する。無効化/削除はpayload破損を読まず扱い、有効化と起動だけを全検証する。実画面grant/承認/失効の主体を既存Controller/ScreenPortsから移さない。

## リスク / 留意点
旧台帳/旧reader/互換性/初回移行は追加しない。通常の未管理Entryは正規機能で、package管理操作は上書きしない。別root/scope/code改変で検証を迂回せず、falseの代わりにtrueを返すadapterは作らない。removeは登録だけを外しcode/dataを保持、disableは壊れたpayloadでも現在登録へ停止意図を保存する。writeの取消/期限/commit/cleanupは既存observer/Contextの実終端まで所有する。

## テスト方針
本子は管理Storeのpure/実IO、CLI実process、resolverの単独契約を確認する。実Rust/完全Node SDK配布物→導入→実server/現在WS grant→承認/失効/再起動と全Vue/全smokeの横断結合は親testへ集約する。必要な実serverテストはこの子で追加/compileし、実行結果を親で初めて受入に使う。T1–T3は状態/安全/CLI/公開接点なのでtaskcheck対象。T4は自前product差分のないformal test/reviewで個別taskcheckを数えない。crossとfresh final、修正再reviewを省略しない。

## タスク
- [x] T1: 管理Storeへenable/disable/removeを追加する
  対象: 親research A1/A2、architecture package/managed、managed/mod.rs/store.rs/store_tests.rs、host registration identifier接点、managed実IO tests
  依存: なし
  AC: AC3, AC4, AC5, AC6, AC7
  検証: 有効化の全検証とcommit内再検査、無効化の破損非依存、bindingに対応する削除とcode/data保持、現在id/scope/CAS/manual競合、実IO取消/期限/commit/cleanup、重要taskcheck。
- [x] T2: 明示scopeの管理CLIと手順を接続する
  対象: 親research A7、sodactl/plugin.rs/main.rs、plugin_managed実CLI tests、docs/extension-packages.md、scripts/smoke_package_format.py
  依存: T1
  AC: AC3, AC4, AC6, AC7
  検証: strict id/scope/flags、実CLI enable/disable/remove/更新/破損停止/登録削除後保持、signal/期限/出力effect、既存pack/inspect/install/list、恒久smokeへの包含、重要taskcheck。
- [x] T3: 実serverのContext付きpackage resolverを接続し親の実結合試験を用意する
  対象: 親research A5/A6、server Cargo.toml/runtime/extensions.rs、新extensions/package.rs、LaunchResolver接点、server tests/extension_commonと新extension_packages.rs、scripts/smokeの既存extensions経路
  依存: T1, T2
  AC: AC4, AC5, AC6, AC7
  検証: state directory/Desired実scope-root由来の検証と正常な通常Entry、改変/欠落/別root/対象不一致の拒否を単独resolver契約で確認。Controller既存前後recheck/承認/epoch/実ScreenPortsを維持。親のRust/Node実server・実画面grant用testをcompileし、実結合実行は親へ残す。重要taskcheck。
- [ ] T4: consumerのformal test/cross/fresh reviewを記録する
  対象: 本子test-result/review、T1–T3のscoped commandと保存証跡、committed外部package smoke
  依存: T1, T2, T3
  AC: AC3, AC4, AC5, AC6, AC7
  検証: test/review工程で消化。親へ未結合の穴と実行すべきcommandを渡し、子review完了後に親統合testへ自律継続する。
