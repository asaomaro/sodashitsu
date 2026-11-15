# タスク: native端末幅

## 分割 / 順序
root直列、T1は幅public APIと全consumer/probeのatomic直接変更。T2はcurrent資料/14smoke入口、T3はtest/review/deliverで消化。taskごとlocal commit、途中pushなし。次の端末quirk整理へ継続。

## リスク / 検証
compactCell/正常Unicode/OwnerReplica/予算を維持。旧幅enumを別名へ残さない。probe schema2は旧formatreaderなし、Node参考profileをcandidateへ渡さない。全consumerコンパイル、native幅/state/role/finite/Cell/Pythonrunner試験、releaseの2入口、重要T1taskcheck/cross/fresh final/committed外部14smoke。旧端末oracleはcurrent acceptanceに実行しない。

- [x] T1: 幅profile/hookを削除しnative全consumer/probeへ直接更新
      対象: research A1–A4、terminal src/lib.rs/src/widths.rs、owned alacritty src/term/mod.rs幅field/default/setter/input、tests compat.rs/response_role.rs/new native_width.rs、examples terminal_smoke.rs/engine_memory.rs、tools/perf terminal_engine_memory.py/reference_engine.mjs/compare_cells.py/test_terminal_engine_memory.py、tools/compat/terminal widths.json/width-license.json/capture-widths.mjs
      依存: なし
      AC: AC1, AC2, AC3
      点検: 公開API/標準幅/測定producer-consumer重要taskcheck、native試験/allconsumer compile/static/release2入口/root監査、local commit
- [x] T2: current資料とproduction起動確認を同期
      対象: research A4/A5、third_party/alacritty_terminal/SODASHITSU.md、docs terminal-core.md/migration terminal-engine-memory.md/progress.md、native親tasks、.aidev/config.yml（14本目terminal）、現work証跡
      依存: T1
      AC: AC1, AC2, AC3
      点検: root幅/残存範囲/性能未受入の整合とcross、local commit
- [ ] T3: 外部smoke・fresh final・local着地（test/review/deliver）
      対象: 現work test-result/review/state/metrics、committed外部worktree
      依存: T2
      AC: AC1, AC2, AC3
      点検: native14入口、fresh final/修正再review、local着地から残るkernel/query/parser/metadata整理へ継続
