# 親計画: current PJファイルfamily

## 方針 / 分割判定
AC正典はrequirements.md「完了条件」「相互作用の受け入れ基準」のAC1〜AC7/AC-I1〜I5。designのcurrent API/FS/権限・scope/資源/UI/異常系とarchitectureの3境界を実装する。root実装/一次source、重要taskcheck/cross/fresh final/修正再review、taskごとlocal commit、途中push無し。

Core・actual runtime・UIは単独のfixtureだけでは利用者価値を受入できない高結合であり、全体数十fileのため単層subtaskへ分割。01-coreはpersist局所拡張とpure DTO/Context FSだけ、02-runtimeは実auth/PJ epoch/owned scheduling/HTTPだけ、03-uiはtyped client/modal/served DOMだけ。子のreview後に親全結合test/review/local deliver。多段split/子deliver無し。共通primitiveを独立refactorとして先行deliverしない。

## 順序 / producer→consumer契約
01のstrict request/status/read ticket・Context FSとprivate default保持を02が使う。02のactual caller/current Source epoch/有限scope/document一回消費/実effect・cleanup/known statusを03が直接扱う。03はunknownを自動再送せず、実browserで保存・競合・focus・PTY非漏洩を確認する。親で実FS→実API→実Vueとshutdown/通常restartの穴を閉じる。

## リスク / テスト方針
primitive policy拡張は既存private UID/mode/0600を緩めない。sourceはPJ-only epochで無関係なfocus/layoutに失効させず、ABAで再利用しない。read ticketは権限を持たず同owner/current scopeで一度保存する。IO/commit/rename/cleanup/effectとcaller lifetimeを分け、actual blocking closureがStateFiles leaseを持つ。readonly504とsoft limited、write unknownを混同しない。
重要保存/状態/権限/所有/shape taskはtaskcheck。docs/testだけはcross。actual named failure/一箇所変異/実build/exact復元、変異中は他edit/build/review無し。rootが一次source照合、別contextは内部点検だけ。実state/稼働server/元repo/固定参照を不変更、private fixtureだけ。外部committed独立target恒久smoke、重複除外unique、関連回帰だけ。残Git/remote/operator/desktop/T8〜T13/他OS/性能は未完了で引き継ぐ。

## タスク
- [x] T1: operation-bound primitiveとcurrent file Coreを子reviewまで実装する
  対象: research A1,A2,A3,A7、architecture persist/workspace-files、01-core、crates/persist/src/file.rs/atomic.rs、crates/workspace-files（新）、Cargo.toml/lock
  依存: なし
  AC: AC2, AC3, AC4, AC5, AC7
  検証: private default不変/明示policy/descriptor一覧/nlink/mode、strict DTO/path/budget、実FS stable read/list/search/versionとprepare→final check→current predicate→rename/effect。認証/実HTTP/UIは親へ残す。
- [x] T2: actual caller/PJ epoch/有限service/保存結果/HTTPを子reviewまで実装する
  対象: research A3,A4,A5,A7、architecture server、02-runtime、Source/workspaces（新）、caller（private移動）、runtime/files（新）、HTTP/startup/shutdown
  依存: T1
  AC: AC1, AC2, AC3, AC4, AC5, AC7
  検証: 実AuthService/current Source/ABA・失効、read ticket一回/競合/lost reply、有限owner/readonly deadline/soft部分結果/write commit/effect/cleanup/StateFiles lease、実HTTP通常restart。served UIの穴は親へ残す。
- [x] T3: current typed client/modal/実browser/恒久smokeを子reviewまで実装する
  対象: research A6、architecture web/test、03-ui、web/src/files/client/components/WorkspaceFiles.vue（新）/App.vue/関連CSSとtests、scripts/smoke、docs
  依存: T2
  AC: AC1, AC3, AC4, AC5, AC6, AC7, AC-I1, AC-I2, AC-I3, AC-I4, AC-I5
  検証: exact DTO/known ID/一回save/manualstatus、実DOMのdirectory/search/read/edit/save/競合、dirty確認/late/current scope/focus/textarea通常操作/PTY非漏洩、関連display/app/terminal回帰。全API結合は親で確定。
- [ ] T4: 親全結合と独立最終review/local deliverを行い残機能へ進む
  対象: 全12AC/子未結合一覧、実FS/current auth/API/served Vue、committed独立target恒久smoke、docs/migration/progress.md
  依存: T1, T2, T3
  AC: AC1, AC2, AC3, AC4, AC5, AC6, AC7, AC-I1, AC-I2, AC-I3, AC-I4, AC-I5
  検証: 親coding無し、test/review/deliverで消化。子後のactual結合/回帰/committed smoke、cross/fresh final/strict verify、task local履歴保持。T7/T8全体/他OS/性能を完了にしない。
