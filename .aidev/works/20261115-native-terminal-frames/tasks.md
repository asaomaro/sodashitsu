# タスク: native端末フレーム

## 方針 / 順序
root直列でT1 native codecと全Rust consumerをatomic置換。T2 production smoke/scripts/資料を同期。T3はtest/review/deliverで実施する。十数fileで不可分のAPI切替なのでsubtask化しない。各task local commit、pushは全親task完了後。

## リスク / 留意点
旧TextDecoder/文字列ID/RangeError/compat aliasを残さない。snapshot以外のbytesはUTF8処理しない。容量をallocation前に検査、UTF8/BOM/寸法/nil/全headerprefixを正負確認。共有line診断は呼出し名とnative通常試験へ同期し、そのcodec整理は後続leafへ残す。旧共通fixtureは親T3まで未使用履歴として残り、現行受入にしない。

## テスト方針
protocol defaultのnative frame正負/借用/UUID/capacityとCLI実行file/hex/error/line通常入力。重要T1 taskcheck、T2 doc/testはcross。fmt/clippy/全workspace compiler check、native release入口、committed外部auth+domain+frames smoke、cross/fresh final/修正再review。旧JSON/line oracle一致をこのleafの受入として走らせない。

## タスク
- [x] T1: nativeフレームと全Rust consumerを直接置換する
      対象: protocol Cargo/src/lib.rs、tests/oracle.rsを削除し新規frames.rs、sodactl src/main.rs/tests/cli.rs/lines.rs、sodactl Cargo dev依存、Cargo.lock / research A1–A3
      依存: なし
      AC: AC1, AC2, AC3
      点検: version/UUID/UTF8/生bytes/上限/consumerのtaskcheck、scoped tests/clippy、local commit
- [ ] T2: native release smokeと資料・親進捗を同期する
      対象: scripts/smoke_frames.py/smoke_lines.py/smoke、.aidev/config.yml、docs/terminal-frames.md（新規）/compat.md先頭、docs/migration/progress.md、native親tasks、現work証跡 / research A3–A5
      依存: T1
      AC: AC1, AC2, AC3, AC4
      点検: root旧frame参照不在audit、static/workspace check/release、cross、local commit
- [ ] T3: 外部起動確認・fresh final・local着地（test/review/deliver工程）
      対象: 現work test-result/review/state/metrics、committed外部worktree
      依存: T2
      AC: AC1, AC2, AC3, AC4
      点検: auth/domain/frame production smokeと独立最終review、親T2は部分更新、次JSON/extensionへ継続
