# タスク: native terminal engine

## 分割 / 順序
root直列。T1はparser→Term→typed events/context/metadata→Session/tests/examplesの型接続が不可分なのでatomic直接切替する。一時old型bridgeなし。source/fixture/toolの包括物理整理は独立して検証できる次cleanup leafへ分ける。T2 current資料/production、T3はtest/review/deliverで消化。task別local commit、途中pushなし、leaf後も親T3を継続する。

## リスク / テスト方針
Compact Cell/rare ownershipとRow safe swapを必ず保持。string途中/overflow/cancelを成功commitしない。OwnerReplica/queueとjournal/metadata/geometry/context寿命を重要点検する。旧oracle一致ではなくnative正負/実起動で受入。負対照では他build/test/変更を並行せず、exact bytes/hash復元と再build/正対照を残す。

- [x] T1: native parser/kernel/facadeと全producer/consumerを直接切替
      対象: research A1–A9 / architecture Producer節、third_party/vte/src/lib.rs/ansi.rs/xterm_params.rs削除、owned alacritty event.rs/term/mod.rs/term/query.rs削除/grid/row.rs/term/cell.rs flagsとcell/storage.rsの未使用extra-only helper/専用test削除、terminal src/lib.rs/view.rs/metadata.rs/query.rs削除/new context.rs/events.rs、tests session/response_role/native_widthと旧kernel/parser/query専用5fileの削除/置換、新native_parser/native_engine/native_metadata試験（必要なら統合）、examples terminal_smoke/engine_memory（必要箇所だけ）
      依存: なし
      AC: AC1, AC2, AC3
      点検: 公開API/有限状態/所有/geometry重要taskcheck、native正負/分割/取消/overflow/Cell/Row/role/replay/全consumer compile、pixel桁あふれ負対照、local commit
- [x] T2: production資料・親進捗・owned範囲と検証を同期
      対象: research A4–A6、docs terminal-core.md/migration progress.md/terminal-engine-memory.md（必要時）、owned alacritty/vte SODASHITSU.md、native親tasks、既存14smoke入口/scripts（必要時）、現work証跡
      依存: T1
      AC: AC1, AC2, AC3
      点検: root旧API/quirk/残存artifact/Cell所有監査、static/fmt/release端末/現行probe3scenario、cross、local commit
- [ ] T3: 外部smoke・fresh final・local着地（test/review/deliver）
      対象: 現worktest-result/review/state/metrics、committed外部worktree
      依存: T2
      AC: AC1, AC2, AC3
      点検: native14入口、fresh final/修正再review、local着地から旧artifact包括cleanupへ継続し親T3完了を目指す
