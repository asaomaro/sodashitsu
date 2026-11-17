# タスク: current task値／安全な指示snapshot／背景plan

## 実装方針
親design/architectureの01-core範囲に固定する。current wireとpure argv→pinned fileとbounded IO→domain background planの順に、rootが実装・一次照合する。actual認可やserver保存/PTY結合は02/親へ残し、featuresをまだ告知しない。全taskの検証と独立点検後にそれぞれlocal commit。

## 作業順序と依存関係
下の依存に従う。task値は後続のIO／server／SDKの正典とする。Core crateにController/PTY依存を持ち込まない。

## リスク / 留意点
actual blocking作業がFDと取消/枠を所有する。Core identity値は認可ではない。file snapshotを再読出しpathやshell文字列へ戻さない。元repo/固定参照/実state/モデルは不変更。通常focus/active tab不変、初期指示は永続化しない。

## テスト方針
strict current JSON、5kind direct argv、限界値、metadata/read前後とFS置換/FIFO/UTF8/NUL/empty/64KiB、IO取消/queue/actual join、背景UUID/layout/focus不変をscoped unitと隔離probeで確認。重要保護に一箇所変異とnamed failure/exact復元。T1〜T3は公開契約/FS/状態を扱うためtaskcheck、最後cross/fresh final。外部committed targetでcore smoke。実SDK/UI/Authority/保存/process所有の全結合は未受入として親へ残す。

## タスク
- [x] T1: strict current task DTO／status／5kind argv／finite limitsを作る
  対象: 親research A6/F1〜F4、architecture Core、crates/tasks/src/{lib,values,status,kind,limits}.rs（新規）、Cargo.toml/lock
  依存: なし
  AC: AC4, AC5, AC7
  検証: exact keys/UUID/path/enum/nullable/status関係/duplicate JSON/入力予算、5kind literal argvとNUL/UTF8/size境界、固定codeとDebug秘匿。taskcheck対象。
- [x] T2: pinned指示snapshot／directory lease／bounded owned IOを作る
  対象: 親research A1/F10〜F12、architecture file/IO、crates/tasks/src/{file,io}.rs（新規）、artifacts::SelectedFile::project_identity
  依存: T1
  AC: AC2, AC3, AC5, AC7
  検証: real regular file/64KiB/invalidUTF8/NUL/empty/symlink/FIFO/置換/root identity、snapshot一致、pinned cwd lease、IO active2/queue8/caller Drop/deadline/started shutdown join。taskcheck対象。
- [x] T3: 同tabの背景task paneをpure planで作る
  対象: 親research A2/F9、architecture domain、crates/domain/src/operations.rs／task_operations.rs（新規）、同tests
  依存: T1
  AC: AC3, AC5, AC7, AC-I4
  検証: current UUID/new ID/layout bounds、同tab隣接/focusとactive workspace/tab不変、zoom解除、bad binding/project/上限の非破壊拒否、public Editにprivileged field無し。taskcheck対象。
