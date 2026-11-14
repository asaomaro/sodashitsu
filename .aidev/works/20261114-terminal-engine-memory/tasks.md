# タスク: エンジン実メモリ比較

## 実装方針 / 分割
小規模な測定toolとして同一workで逐次実装する。T1原典抽出/子protocol→T2Rustrelease子→T3supervisor/統計/境界検証→T4反復実測/報告→T5全体検証/最終review。製品の内部表現は変更せず、測定後の最適化は別work。通常のtaskごとlocal commit、途中push無し。

## リスク / テスト方針
frozen/outside/hashと測定childへのcompiler混入、実履歴数/幅proxyの誤表示、部分stdout/timeout/exit/reuse/collectorfailure、GC前後の混在、失敗raw上書きがリスク。明示childをfinally回収する重要taskは独立taskcheck。原典照合はrootのみ。既存sampler testsと新supervisor境界tests、実Node/Rust短いsmoke、全72trial・両GCphaseを検証。Rust example追加のみのためworkspace fmt/clippy/test/releaseを1回、外部committed13smokeとbenchmark smoke、cross/最終別context reviewを行う。doc-only T4はcrossへ。

## タスク
- [x] T1: frozen engineの最小JS子と生成manifest
      対象: tools/perf/reference_engine.mjs（新規）、tools/compat/output.mjsのcheckOutputBoundary（参照のみ）、tools/compat/terminal/query-metadata-sources.json（参照のみ）。research A2/A4。
      依存: なし
      AC: AC1, AC2, AC4
      点検: taskcheck（guard/outside/子lifecycle/protocol）、rootで原典hash/宣言照合、local commit
- [ ] T2: finite Sessionのrelease memory子
      対象: crates/terminal/examples/engine_memory.rs（新規）。research A3/A4。
      依存: T1
      AC: AC1, AC2, AC4
      点検: taskcheck（readiness実保持/入力/journal/終了）、local commit
- [ ] T3: 逐次測定supervisor・raw/統計・境界tests
      対象: tools/perf/terminal_engine_memory.py/test_terminal_engine_memory.py（新規）、sample_linux.py（参照のみ）、必要.gitattributes。research A1/A4。
      依存: T1, T2
      AC: AC1, AC2, AC4
      点検: taskcheck（timeout/失敗記録/exit/PID/phase/statistics）、実両engine smoke、local commit
- [ ] T4: 全case実測と判断・台帳
      対象: 現work raw/environment/results、docs/migration/terminal-engine-memory.md（新規）、docs/migration/performance.md/progress.md、親tasksT3。research A5。
      依存: T3
      AC: AC1, AC2, AC3
      点検: rootでsource/実値照合、doc/evidenceのみcross/final、local commit
- [ ] T5: 全体checks/外部smoke/最終review/local着地（test/review工程）
      対象: 現work test-result/review/evidence、workspace checks、外部committed worktree。
      依存: T4
      AC: AC1, AC2, AC3, AC4
      点検: 自前製品差分なし。別context最終review/修正再review。親T3は閉じず次の最適化へ継続
