# レビューガイド: 拡張タスクの準備・保存・起動

## 変更概要 / 目的
許可された実拡張の現在main/viewと明示projectに指示snapshotを結び、同じタブの背景ペインへ一度だけ担当CLIを起動する。prepareではprocess/paneを作らず、既知IDのstartが保存と起動を所有する。Node版移行・互換処理は含まない。

## 処理フロー
```mermaid
flowchart LR
  A[現在Authorityとinstance世代] --> B[有限recordとowned prepare IO]
  B --> C[既知ID startと共有32queue]
  C --> D[dequeue後Preparedをguard外へ移動]
  D --> E[背景paneを未起動で保存・公開]
  E --> F[再検査と非起動資源待ち]
  F --> G[現在権限・取消・期限でcommit]
  G --> H[owned blocking spawnと独立reap]
```

## 主要な変更箇所
- `runtime/tasks/targets.rs`: Registry→Source→recordsの現在性、instance epoch、通常Source競合Busyと実失効の区別。sweep側もBusyを延期する。
- `runtime/tasks/prepare.rs` / `owner.rs`: 有限records/IOとcaller取消後の実settlement。FDの最後のdropはguard外。
- `runtime/tasks/start.rs`: metadata-only TaskJob、既知IDの単一受理、dequeue時のpayload移動、lost-token observer、commit後の結果所有。
- `runtime/panes/task_jobs.rs`: launch-before-saveを避けた未起動保存、actual effect/cleanup、最終commit、生成済みpane保持。
- `runtime/panes/owner.rs`: PreparedStartとactual closureへのInitialLaunch directory lease、未知spawn panic時のnamespace保持。
- `runtime/extensions/control.rs`: actual AgentStart/current providerに限る5methods告知。scopeとbindingはmethodでも再確認する。

## 検証と限界
current server247＋Core29 unique276、負対照26（T1 9/T2 3/T3 10/T4 4）。タスク点検should1修正後再点検0、cross0。保存不明/cleanup失敗/起動失敗/commit前後の失効・取消・期限/通常shell再開/private NDJSON/native PTYを検証。外部committed releaseと実server起動はtest-result.mdへ記録する。`started`はOS spawn acknowledgementであり、CLI/modelの準備や作業完了ではない。

両SDK/実作者/served Vue・キーボード/focus/通常PTY漏れは03と親で検証する。operator/task.prompt/desktopや他OS/正式性能は上位へ残し、全T7完了とは扱わない。
