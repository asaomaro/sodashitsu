# 親計画: readonly work inspection

## 実装方針 / 分割判定
参照正典: 同directoryの [requirements.md](requirements.md)「完了条件（受け入れ基準）」「相互作用の受け入れ基準」、[design.md](design.md)「インターフェース / データ構造」「所有・状態遷移」、[architecture.md](architecture.md)「コンポーネント / モジュール」「tasks への申し送り」。research A1〜A7は同directoryの [research.md](research.md)「実装アンカー（変更前snapshot）」の項目を指す。子は同directory配下 `01-core/`、`02-runtime/`、`03-ui/`。
AC正典はrequirementsの12項目、current契約はdesign、責務/所有はarchitecture。Core→actual runtime→Vueを単層subtaskに分割する。全体数十fileで段階reviewの価値があり、Coreだけでは実認証、runtimeだけでは画面操作を受入できない高結合の機能。独立deliver可能なrefactorではない。共通認証/FSの全面作直しや互換readerを別taskとして先行追加しない。

## 作業順序と依存関係
01-coreがstrict DTO/metadata/非Deserialize catalogue/Context読取を提供し、02-runtimeがactual CallerGrant/PJ epoch/owned IO/HTTPへ接続、03-uiがcurrent APIだけで表示する。各子はtasks/coding/test/review、最後に親統合test/review/local deliver。子単独の検証で他層を受入済みにしない。

## リスク / 留意点
公開files.readの書込quotaを使わない。metadata discoveryと実CLI enabled/permissionを混同しない。global資料を読んでもPJ物理identityを前後で検査する。Source gateとIOを分け、record採用はactual auth/current binding内、large dropは外。symbolic linkのconfigured root/childの違いを守り、別rootへfallbackしない。metadataを実行せずunknown YAMLもboundedにparseする。全jobをactual settlementまで所有する。

## テスト方針
root実装/一次source照合、重要protocol/FS/state/権限/IO taskcheck、全子cross/fresh final/修正再review。docs/testだけはcross。実変異→build→named FAILED→exact復元、変異中の別編集/検証/review無し。private HOME/config/PJ/admin/portで実FS→HTTP→served Vue、関連回帰、committed独立target恒久smoke。taskごとlocal commit、途中push無し。上位残機能/他OS/正式性能は未完了と明記。

## タスク
- [x] T1: readonly Coreを子reviewまで実装する
  点検: IO/安全/公開protocolを扱う。子の該当taskでtaskcheck、子cross/fresh final、親family cross/fresh finalの対象。
  対象: research A1,A2,A7、architecture work-inspection Core、01-core、crates/work-inspection（新）、Cargo.toml/lock
  依存: なし
  AC: AC2, AC3, AC4, AC5, AC7
  検証: strict DTO、bounded YAML、fixed roots/規約/同名/部分結果、実FS version/link/UTF8/上限、selected read/resourceとPJ/root/metadata変更。実認証/HTTP/DOMは親へ残す。
- [x] T2: actual caller/PJ/IO owner/HTTPを子reviewまで実装する
  点検: 認証/状態/実所有/公開protocolを扱う。子の該当taskでtaskcheck、子cross/fresh final、親family cross/fresh finalの対象。
  対象: research A3,A4,A7、architecture runtime、02-runtime、runtime/files/inspection.rs（新）、runtime/work（新）、http/work.rs（新）、Shared/transport
  依存: T1
  AC: AC1, AC2, AC3, AC4, AC5, AC7
  検証: actual auth/別owner/失効/PJ ABA/物理置換、finite catalogue/IO/deadline/abort/stop/lease、actual API/secret非露出/旧wire無し。served DOMは親へ残す。
- [x] T3: current Vue/modal/browser/恒久smokeを子reviewまで実装する
  点検: 公開protocol/非同期状態/操作を扱う。子の該当taskでtaskcheck。docs/test-onlyは子crossへ集約し、子fresh finalと親family cross/fresh finalは省かない。
  対象: research A5,A6,A7、architecture Vue/tests、03-ui、work-inspection.ts/work-client.ts/WorkInspection.vue（新）、App.vue、tests/smoke/docs
  依存: T2
  AC: AC1, AC3, AC4, AC5, AC6, AC7, AC-I1, AC-I2, AC-I3, AC-I4, AC-I5
  検証: strict client/one owned request/latest/current publication、served dialogのkind/list/rules/body/resource/back、late/PJ/focus/IME/PTY、関連回帰。
- [ ] T4: 親全結合/独立最終review/local deliverを行い後続へ進む
  点検: 自前product差分の無い統合test/review/deliver確認なのでタスク単独taskcheckへ加算しない。family cross/fresh finalを行う。
  対象: 全12AC/子未結合一覧、actual FS/Source/API/served Vue、独立target smoke、docs/migration/progress.md
  依存: T1, T2, T3
  AC: AC1, AC2, AC3, AC4, AC5, AC6, AC7, AC-I1, AC-I2, AC-I3, AC-I4, AC-I5
  検証: 親coding無し、統合test/review/deliverで消化。子後actual結合、cross/fresh final、strict verify、local履歴維持。T7/T8全体/他OS/性能を完了扱いにしない。
