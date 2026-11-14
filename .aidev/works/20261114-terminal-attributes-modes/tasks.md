# タスク: 端末属性とmodeの互換

## 実装方針 / 分割
固定oracle/primary evidence→小さいVTE hook→kernel opt-in state→公開観測/比較/起動確認→全体検証を直列に進める。新規独自ロジックは数fileで、parser/kernel/facadeを共同検証する小〜中規模。VTE importは3library sourceの固定監査単位として扱い、subtask化しない。T2–T4はparser/state/保存復元に関わるためtaskcheck、fixture/docsはcross/finalへまとめる。全taskごとlocal commit、途中pushなし、着地しても親残タスクへ継続する。

## 作業順序と依存関係
下の依存に従う。原典/外部の照合はrootだけが行い、独立点検は内部差分/契約に限定する。

## リスク / テスト方針
- VTE default false/no-opとnative enable前の挙動をgeneric Handler trace/実Termで検査する。色引数をSGRに誤解しない。元の47caseを保った92case×2profileでactive projection87一致/5query残差を固定する。
- 新flagsの保持・解除・cursor復元current extended attrs/pending wrap・DECSTR/RIS・soft wrapのnative前行marker・wide gap・scroll margins・分割/checkpointを確認する。
- budgets/admission無変更/Poisoned/owned projection増幅防止を維持。fix-only負対照とexact bytes/hash復旧を保存する。
- fmt全workspace member、clippy全features全targets、workspace tests/default/release、外部detached worktree既存13smoke。foreign codeはhash/patchで監査する。

## タスク
- [x] T1: 拡張oracle/固定primary情報/再採取・試作比較証拠を配置
      対象: tools/compat/terminal/{attributes-modes.json,capture-attributes-modes.mjs,attributes-modes-sources.json,known-differences.json（後taskで最終更新）}、現workのreference/研究probe/各sha・patch・成果物、.gitattributes。research A1/A4/F13/F16/F17。
      依存: なし
      AC: AC1, AC3, AC4
      点検: fixture/docsとしてcross/final、全byte再生成確認後local commit
- [x] T2: VTE所有importと既定無効の3hook、generic default trace
      対象: third_party/vte/{Cargo.toml,src/ansi.rs,src/lib.rs,src/params.rs,LICENSE-*等}、alacritty Cargo.tomlのpath、Cargo.toml/lock、tools/compat/terminal/{vte-sha256.json,vte.patch,kernel-sha256.jsonのmanifest同期}、crates/terminal/tests/parser_defaults.rs（新規）。research A3/F12/F14/F18、architecture parser。
      依存: T1
      AC: AC2, AC3, AC4, AC5
      点検: taskcheck（既定callback同一/色iterator/soft reset/依存固定）、local commit
- [x] T3: opt-in kernel flags/mode/BS/reset/cursor restore（Row lifecycleに必要なC0 parser hookを含む）
      対象: third_party/alacritty_terminal/src/term/{mod,cell}.rsとgrid/{row,storage}.rs、view.rsのnative_flags u32への最小型同期、同SODASHITSU.md、vte/src/ansi.rsのC0 hookとparser_defaults.rs、tools/compat/terminal/{kernel-sha256.json,kernel.patch}、crates/terminal/tests/kernel_compat.rs（新規）。research A1/A2/F3–F11/F15、architecture kernel。
      依存: T2
      AC: AC2, AC3, AC4, AC5
      点検: taskcheck（default/opt-in/属性/45/独立row wrap/明示space/lifecycle/resize/margin/wide/pending/復元/dirty）、local commit
- [x] T4: Session/View結線、92case比較とrelease smoke/制約台帳
      対象: crates/terminal/src/{lib,view}.rs/tests/{session,compat}.rs/examples/terminal_smoke.rs、tools/compat/terminal/known-differences.json、docs/terminal-core.md/docs/migration/progress.md/AGENTS.md/README.md、親tasks.md、必要な監査README。research F13/F17/F18、design公開API/資源、architecture facade。
      依存: T3
      AC: AC1, AC2, AC3, AC4, AC5
      点検: taskcheck（新属性/型幅/canonical row getter/論理下線/予算/partial parser/checkpoint）、local commit。--terminalを拡張し入口13本は維持
- [x] T5: 全体checks/外部13smoke/最終reviewとlocal着地（test/review工程）
      対象: 現work test-result/review/evidence、workspace checks、source再採取/各vendor監査、外部worktree artifacts。
      依存: T4
      AC: AC1, AC2, AC3, AC4, AC5
      点検: 自前製品差分なし。cross/独立最終review/必要修正再review、親T3未完了を保って次workへ
