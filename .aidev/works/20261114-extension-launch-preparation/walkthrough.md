# レビューガイド: 拡張起動準備

## 変更概要 / 目的
既存transportの直前にstdの環境/Node探索を追加する。Rust本体のcurrent_exeをNodeと取り違えず、既存JS拡張と新native拡張へ移行できる準備API。
差分の大部分は旧TSから採取した72ケースのfixture。製品実装はlaunch.rsの単一同期module。

## 重要ポイント / 処理フロー
`build_environment` → `resolve_node`（JSのみ）→ `LaunchSpec` → 既存`process::spawn`。
承認/controllerは今回の外。prepareでは候補を実行しない。
- crates/extension-host/src/launch.rs:95 — 17管理キー除去、project PATH安全化、明示URLだけ追加。任意API_KEY等は維持する。
- crates/extension-host/src/launch.rs:137 — filesystem候補探索、自己dev/inode比較でsymlink/hardlinkも排除。Node真正性・versionや検査後置換は保証しない。
- crates/extension-host/src/launch.rs:200 — native/JSはargv、legacyはraw shell syntaxを維持。
- scripts/smoke_launch.py:18 — 指定runtimeに隔離bin/nodeからリンクしてPATH探索を検証。別名runtimeはcheck_launch_override.pyのmarkerで確認する。

## 検証 / リスク
全体37tests、旧builder oracle72ケース、default dependency無し、release build、外部snapshotでsmoke4本。修正前失敗/復元後成功のraw証跡はtest-result.md。
Linux限定。上位登録/承認/scope/JSON/rate/restart、他OS、server/TUI/desktopと正式性能評価は後続。稼働環境へは適用していない。
