# タスク: compact Cell

## 実装方針 / 分割
基準の固定とrich baseline→test-only storage→全accessを共同で切替→統合検証/実測/文書→最終test/review。Cellの全fieldとgeneric traitの切替は共同compileが必要なので同じtaskにまとめるが、unsafe核は先にtest-only moduleで独立点検する。中規模の不可分変更としてsubtask層は使わず、検証可能なlocal commitで刻む。実装はrootだけが直列、一次照合もroot。途中push無し。

## リスク / テスト方針
tag/論理bit31・COW/clone/drop/guard unwind/SendSync、NoneとSome(empty)、current extraを保つrestore、whole template cloneのwide/spacer、serdeから内部pointerを作らないこと、PSS/CPUの条件差がリスク。Miri strict prototype5testsとnative132tests/serde330旧goldを起点に、production storage/Miri/ASAN/functional133×2/50pathと元47/92不変を検証する。重要T1/T2/T3にtaskcheck、T4はtest/doc中心なのでcross/finalへ。workspace fmt/clippy/test/default/releaseを必要な変更後1回、外部13smokeと新rich benchmark、fresh最終review/修正再reviewを必須とする。

## タスク
- [x] T1: semantic330と比較器/rich baselineを先に固定する
      対象: tools/compat/terminal/{cell-semantics.json,cell-semantics-sources.json,cell-check/Cargo.toml,cell-check/src/lib.rs,cell-check/Cargo.lock}（新規）、crates/terminal/examples/engine_memory.rs、tools/perf/{reference_engine.mjs,terminal_engine_memory.py,test_terminal_engine_memory.py}と新compare_cells.py、現work baseline証跡。research A5/A6、design性能比較。
      依存: なし
      AC: AC1, AC3, AC4, AC5
      点検: taskcheck（実入力/Ready/CPU/PSS/old-new baseline出所/失敗回収）、serdegold原典330はrootで照合、local commit。Cell本体はまだ変えない
- [x] T2: provenanceを保つ16byte storageと所有テスト
      対象: third_party/alacritty_terminal/src/term/cell/storage.rs（新規）、cell.rsへのcfg(test) module入口のみ、kernel-sha256.json/kernel.patch、SODASHITSU.md。research A1/A7、architecture所有guard。
      依存: T1
      AC: AC2, AC3, AC5
      点検: taskcheck（全unsafe/Arc count/tag/high flag/NoneSome/thread/panic）、通常native lib/Miri strict/ASANのstorage tests、local commit。test-onlyで現Cell24はまだ製品側に残す
- [x] T3: Cell切替・semantic API/serdeと全呼出しを結線する
      対象: third_party/alacritty_terminal/src/term/cell/storage.rsのactivation境界調整、third_party/alacritty_terminal/src/{term/cell.rs,grid/mod.rs,grid/resize.rs,grid/tests.rs,grid/storage.rs,term/mod.rs,term/query.rs,term/search.rs,selection.rs,vi_mode.rs}、crates/terminal/{src/view.rs,tests/kernel_compat.rs}、kernel audit/notices、cell-checkの必要回帰tests。research A1–A4/A7。
      依存: T2
      AC: AC2, AC3, AC5
      点検: taskcheck（default/opt-in/whole template/restore-extra/未知flags/serde/budgets/全access）、functional/native/gold tests、fix-only負対照、local commit
- [x] T4: 統合安全検証・実PSS/処理コスト・受入台帳
      対象: 現work raw/安全/evidence、docs/terminal-core.md、docs/migration/{terminal-engine-memory.md,progress.md,performance.md}、親tasksT3、必要な追加回帰test。research A5–A7。
      依存: T3
      AC: AC1, AC2, AC3, AC4, AC5
      点検: source照合/実測はroot、test/doc/evidenceのみcross/final。もし実装修正が必要ならT3へ戻し、その変更を独立点検。local commit
- [x] T5: workspace/外部smoke/最終review/local着地（test/review工程）
      対象: 現work test-result/review/metrics/evidence、committed外部worktree。
      依存: T4
      AC: AC1, AC2, AC3, AC4, AC5
      点検: 自前製品差分無し。fresh最終review/修正再review、全taskのlocal commitを保持して次未完了workへ継続
