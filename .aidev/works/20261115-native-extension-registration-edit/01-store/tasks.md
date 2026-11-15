# 子タスク: 登録文書の保存core

## 継承scope / 順序
親design/architecture/tasksの01-store境界を継承する。保存producerだけを実装し、controllerの画面/target binding、新HTTP/Descriptor/Vueを追加しない。保存core単体の合格を認可HTTPの受入と扱わない。T1→T2→T3→T4→T5の直列。重要T1–T4はtaskcheck、T5が例/試験/文書だけならcrossへ（製品修正を含む場合は重要taskcheckへ追加）。rootが実装、点検のみ別context。各task検証後local commit、pushしない。

## リスク / 留意点
現在Entry/Documentのprivate型を保ち、旧format/aliasを導入しない。root/child/targetのidentityとsource raw version、CreateOnly、cooperative lock、IO実完了とeffect/cleanupを区別する。same OS非協調writerの完全CASやfsyncを保証しない。新規の空.sodaが残る場合とtemporary cleanup失敗は別。raw/path/argvはDebug/fixed errorに含めない。

## テスト方針
model current/Unicode/合計/他Entry、実fileのstable read・pinned child・nofollow/permissions、prepare後target変更/新規file出現、Storeのversion/merge/cooperative同token race/no-op/異常現在source/停止settlementを確認。重要修正はfix-only負対照→実build失敗→source bytes/SHA厳密復元→再build正対照。他edit/build/test/reviewerと負対照を重ねない。

## チェックリスト
- [x] T1: current Documentの単一Entry編集planを提供する
  対象: 親research A3 `crates/extension-host/src/registration/mod.rs::Document`、必要なら新`registration/edit.rs`、`crates/extension-host/tests/registration.rs`
  依存: なし
  AC: AC2, AC3, AC5, AC8
  検証: 空Document/Add/Replace/Remove、ID一致/重複/不在、scope、他Entry/順、canonical64KiB/16件、Unicode/args/views、identical Replaceの同値。重要taskcheck後commit。
- [x] T2: 安定readとpinned parent直下のchild初期化を提供する
  対象: 親research A1 `crates/persist/src/file.rs::{BoundedFile,ParentDir}`、`crates/persist/tests/files.rs`と必要な同module private試験
  依存: T1
  AC: AC1, AC3, AC5, AC7, AC8
  検証: 同descriptor read前後metadata、変化拒否、context/basename、child missing/create0700、既存mode不変更、symlink/非dir/uid/mode/parent差替え、cancel/no IO継続。重要taskcheck後commit。
- [x] T3: 条件付きatomic commitとCreateOnlyを提供する
  対象: 親research A2 `crates/persist/src/atomic.rs::PreparedWrite`、`crates/persist/src/error.rs::Kind`、`operation.rs::Context`の確実なno-effect分類、`crates/persist/tests/atomic.rs`
  依存: T2
  AC: AC2, AC3, AC7, AC8
  検証: 実prepare後check失敗/effect none、check後新規file出現のno-replace、旧無条件replace/lease/cancel/commit-in-progress/temp/cleanup保持、unsupported backendの拒否。重要taskcheck後commit。
- [x] T4: SourceVersionとcurrent登録文書の実保存を提供する
  対象: 親research A3 新`crates/extension-host/src/store/edit.rs`、`store/mod.rs::{StoreError,WriteOperation}`、参照`store/config.rs`のpermission/祖先規約、必要な共通helper、`crates/extension-host/tests/config_edit.rs`、新固定errorの現在consumer `crates/server/src/runtime/extensions/journal.rs::store_error`
  依存: T1, T2, T3
  AC: AC1, AC2, AC3, AC5, AC7, AC8
  検証: user/project/missing・無副作用read、opaque version、手動bytes/identity/mode変更、lock/tempで自己競合しないこと、merge/最後empty/no-op、raw/unknown/scope/limit、nofollow/owner/mode/祖先、.soda初期作成と自分のidentity、同token別Store race、保留IO/cancel/commit-settlement/cleanup。現在consumerのcompile整合。重要taskcheck後commit。
- [ ] T5: 保存coreの実例・契約証跡と文書を仕上げる
  対象: 親research A6 `crates/extension-host/examples/config_smoke.rs`と既存`./scripts/smoke --config`、`docs/extensions-registration.md`、子の証跡/終了smoke driver
  依存: T4
  AC: AC1, AC2, AC3, AC5, AC7, AC8
  検証: public current保存APIを既存config smokeの終了実例で実行し恒久化。scoped model/persist/store tests、clippy/feature/fmt、cross、子testでscope限定のaidev smoke/生出力/config exact復元、独立子review。試験/docsだけならcross、製品修正はtaskcheck追加。local commit。

## 未結合と子の終点
screen/Registry target binding/Host queue/journal/HTTP/実Rust/Node process/既存Vueとの結合は02-api/親testへ残す。子test-resultでこの穴を明記する。子review承認後にCLIカーソルが02-apiへ進んでも停止せず、親tasksと契約を継承して進める。子のdeliver/PRや親全体完了は記録しない。
