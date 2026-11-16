# タスク: 現在パッケージの導入producer

## 実装方針 / 作業順序
親tasksの01-install境界を継承する。current metadataとheader→準備IO/同Context保存→導入store→CLI/DTOの順に組む。scope再決定/再分割はしない。root直列実装、各重要taskはtaskcheck後local commit、最後にcross/子のformal test/fresh review。途中pushなし。

## リスク / 留意点
全起動でmanagedの既定拒否を先に入れる。header単独検査をpayload検証成功と呼ばない。準備artifactとpublic登録effectを分離し、取消でもIO所有を失わない。元repo/実state不変更。enable/disable/removeと実server adapterは兄弟02、親の実結合受入を子testで代弁しない。

## テスト方針
unitでstrict metadata/header/binding/通常登録/未提供検証拒否、private実IOでNOFOLLOW/有界inventory/準備失敗/取消/cleanup/CAS、CLIでRust/Nodeのinertな導入とread無副作用、Vue current DTOと既存画面を対象にする。実server起動の結合とcommitted全smokeは親へ残す。T1–T4は状態/プロトコル/安全のtaskcheckを実施、T5は自前差分のない検証taskで個別taskcheckを数えない。

## タスク
- [x] T1: strict PackageRef/Entry bindingとPackageHeader・managed既定起動拒否を追加する
  対象: research A1/A4/A5、registration/mod.rs/wire.rsと新package.rs、extension-host Cargo.toml/controller/runtime.rs/launch.rs、extension-package bundle.rs/lib.rs、対応pure tests
  依存: なし
  AC: AC1, AC2, AC5, AC6, AC7
  検証: registration/headerのpure scoped tests、controllerの未提供検証拒否、feature最小compile、重要taskcheck。
- [x] T2: pinned準備file/有界directory一覧と同Contextのcurrent登録編集を追加する
  対象: research A2/A3、persist/src/file.rsと新artifact.rs、persist実IO tests、host/store/edit.rsと同Context tests
  依存: T1
  AC: AC1, AC4, AC6, AC7
  検証: 実FD/no-follow/create-only/owner/mode/上限/取消/後処理/CAS/commit gate、既存store scoped tests、重要taskcheck。
- [ ] T3: current artifactの配置・検証coreとinstall/list Storeを実装する
  対象: architecture package/managed（新規）、extension-package Cargo.toml/lib.rs、tests managed（新規）
  依存: T1, T2
  AC: AC1, AC2, AC4, AC5, AC6, AC7
  検証: Rust/Node container/target、disabled/scope/新UUID/更新/競合、欠落/改変/extra inventory、実IO取消とartifact report、一覧無副作用、重要taskcheck。
- [ ] T4: install/list CLIとcurrent Vue package DTOを接続する
  対象: research A7/A8、sodactl/plugin.rsと必要管理module/main help、web/src/extensions.ts/tests/配布asset、CLI実fixture
  依存: T3
  AC: AC1, AC2, AC4, AC6, AC7
  検証: strict scope/引数・signal/timeout/出力effect、inert実CLI install/list、strict DTO/既存served assets、重要taskcheck。
- [ ] T5: 子のscoped formal test/cross/fresh reviewを記録する
  対象: 本子test-result/review、T1–T4のscoped command/保存証跡
  依存: T1, T2, T3, T4
  AC: AC1, AC2, AC4, AC5, AC6, AC7
  検証: formal test/review工程で消化。親結合未検証を明示し、親や兄弟の受入完了は宣言しない。
