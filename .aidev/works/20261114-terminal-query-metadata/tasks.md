# タスク: query/metadataのfinite互換

## 実装方針 / 分割
T1 fixture/監査→T2 single parserの情報保持→T3 kernel query snapshot→T4 facade/context/metadata→T5全面比較/smoke/docs→T6 test/review着地。新しい独自moduleは数個で、既存parserの固定差分は所有sourceとして監査する。原典VTを二重に実装せず、数十fileを超える独自codeへ広がる場合は再分割する。rootだけがsource/外部を検証、別contextは内部点検のみ。全task local commit・途中push無し。実装は直列。

## リスク / 検証
raw OSC delimiter/abort、u32 main32/sub32、UTF8 C1と非ASCII DCS、group2031/CPR/2026/mouse、source optionと描画overrideの差、metadata/reset/path/case保持と応答所有がリスク。default traceと実Term、133case×2width/50path/元92不変、分割/partial parser/checkpoint、context/notify/admission/Poisoned、fix-only負対照/再build/exact bytes復旧で検証する。workspace fmt（--all無し）/clippy全features全targets/test/default/release、外部detached既存13smoke、別context最終reviewを必須とする。VTE非std/ansiのcfgも最小隔離依存probeで検査する。

## タスク
- [x] T1: 固定query/metadata corpus・採取・根拠を製品側へ配置
      対象: tools/compat/terminal/{query-metadata.json,capture-query-metadata.mjs,query-metadata-sources.json,LICENSE-xterm}、現work研究probe/evidence/reference、必要な.gitattributes。research A4、sources.json/parser-sources.json。
      依存: なし
      AC: AC1, AC2, AC4, AC5
      点検: fixture/docsのみcross/final。133case/path50全byte再採取、元92不変確認後local commit
- [x] T2: VTE std opt-in control parserとdefault trace
      対象: third_party/vte/src/{lib,ansi}.rsと新規xterm_params.rs、SODASHITSU.md/必要license、crates/terminal/tests/parser_defaults.rsと新規parser_controls.rs、tools/compat/terminal/{vte-sha256.json,vte.patch}。research A1/F12–F14、design parser。
      依存: T1
      AC: AC2, AC3, AC5
      点検: taskcheck（既定callback/raw OSC終端/u32/32+32/selected DCS/UTF8/cfg）、local commit。Session既存constructorの結線はT4
- [x] T3: kernelの借用query event/snapshotとsource mode lifecycle
      対象: third_party/alacritty_terminal/src/{event.rs,term/mod.rs,term/cell.rs,term/query.rs（新規）}、SODASHITSU.md、vte/src/ansi.rsのMode From変換とvte監査、crates/terminal/tests/kernel_compat.rsと新規kernel_queries.rs、tools/compat/terminal/{kernel-sha256.json,kernel.patch}。research A2/F2–F5/F8/F14–F15、architecture listener/lifecycle。
      依存: T2
      AC: AC2, AC3, AC5
      点検: taskcheck（default保持、borrow寿命、group/overflow/2026/native response抑止、mouse/option/protected/reset/title amp）、local commit。実SessionへのactivationはT4
- [x] T4: QueryContext/Metadata/path/response/checkpointと公開Session結線
      対象: crates/terminal/src/{lib.rs,query.rs（新規）,metadata.rs（新規）,view.rs必要箇所}、Cargo.toml/lockのurl2.5.8固定、tests/session.rsと新規queries.rs、既存tests/compat.rsとknown-differences.jsonの旧92query5差をゼロへ更新する最小結線、各source監査。research A3/A5、design公開API/振る舞い/path。
      依存: T3
      AC: AC2, AC3, AC4, AC5
      点検: taskcheck（C1変換、既定/追加constructor、metadata Arc、query順序/色case/JSNumber/path50、context/notify journal、admission/Poisoned、旧alias）、local commit
- [x] T5: 133case/2widthとpartial replay・release smoke/台帳
      対象: crates/terminal/tests/{compat,session,queries}.rs、examples/terminal_smoke.rs、tools/compat/terminal/known-differences.json、docs/terminal-core.md/docs/migration/progress.md/README.md/AGENTS.md/親tasks.md、監査更新。research A4、design AC1–6。
      依存: T4
      AC: AC1, AC2, AC3, AC4, AC5, AC6
      点検: taskcheck（全queryとtyped metadata/config/response ownershipが割れない、分割/checkpoint）、crossでT1/docsも確認、local commit。既存--terminalを拡張し入口13本を維持
- [ ] T6: 全体検証・外部smoke・最終review/local着地（test/review工程）
      対象: 現work test-result/review/evidence、workspace checks、外部committed worktree/原典再採取/各owned audit。
      依存: T5
      AC: AC1, AC2, AC3, AC4, AC5, AC6
      点検: 自前製品差分なし。全体検証/独立最終review/修正再review、親T3を閉じず次live/ANSI/PTYへ継続
