# 調査: compact Cell

## 調査の問い
Q1: 現保持/API/serdeの意味は何か。Q2: 小さい表現と安全検証は成立するか。Q3: 変更範囲と実測・性能の入力はどこか。

## 判明した事実
- F1: owned term/cell.rs:139のCellはc/fg/bg/flags/Option<Arc<CellExtra>>、現Linuxで24byte。CellExtraはmarks/underline color/hyperlink、zero-widthはNoneとSome(empty)を区別する（同160–225/LineLength）。Flagsはu32で既知bit0..18だがfrom_bits_retain/serdeは未知32bitも扱う。末尾bit31を私的tagとして使う場合も論理bit31を捨てられない。
- F2: VTE ansi.rs:1090/1205のNamedColorは29variant（0..15と256..268）、ColorはNamed/Spec(Rgb)/Indexed(u8)。現在4byte。Native Colorをそのままunionへ保持すればRGBやNamedを独自encode/decodeする必要がない。型サイズ/所有source hashはlayout-probe.txt/research-sources.json。
- F3: GridCell flagsはgrid/mod.rs:22で&Flags/&mutFlagsを返す。generic resizeにflags_mut().insert/removeがあり、テストusize/charもtraitを実装する。packed/private tagに直接&mutFlagsを返すとtagを壊せるため、値getter/setter/insert/removeへ変更する必要がある。field参照は主にCell/term/mod/query/search/selection/vi_mode/gridtestsとfacade view/kernel_compat tests（rg結果、10程度の実装file）。cはcharのままpublicで保てる。
- F4: term/mod.rs:1012/write_at_cursorはtemplateのfg/bg/flags/extraをコピーする。新表現ではtemplate全体のcloneを使えばrare payloadも1shared Arcとして渡せる。1704/restoreは現在extraを保持し保存cursorのfg/bg/flagsへ戻す独自規則があるので、extraだけを移す契約を維持する。clone全体へ単純置換してはならない。
- F5: serde baselineを元owned sourceのまま採取。Cell330case（全29named/all256indexed/RGB境界/32個のbit/unknown masks/marks/link/Some(empty)/None）をcell-semantics-baseline.jsonへ固定し、cell-semantics-provenance.jsonに元a5a0695/sourceSHA/goldSHAを保存した。現kernel --lib --all-featuresの元unit132件は成功（kernel-baseline-tests.txt）。upstream integration tests/ref.rsはvendorに無いので--libと明記する。
- F6: safe enumでInline([Color;2])/Rare(Arc<...>)を保持する単純案は現ABIでCell24byteとなり縮まなかった。16byte案はchar4+flags/tag4+union8。unionにnative Color2個かArc由来pointerを置き、pointerを整数へ変換しない。これはprototypeのlayout-probe.txtで実測した。12byteにpointerを整数分割する案より局所的なunsafeで済む。
- F7: [Rust pointer一次資料](https://doc.rust-lang.org/stable/std/ptr/fn.with_exposed_provenance.html)は整数へ露出したpointerの再構成に別の制約があり、可能ならstrict provenance APIを推奨する。[Arc一次資料](https://doc.rust-lang.org/std/sync/struct.Arc.html)のinto_raw/from_raw/increment/decrementは元の有効allocation/strong countの条件が必要。[Miri一次資料](https://github.com/rust-lang/miri/)もexposed provenanceの検出制約を明記する。採用判断は16byte unionで元pointerのprovenanceを保持する方を優先する。
- F8: 元環境にMiriは無かった。nightly1.102.0(2026-11-14)/miri/rust-srcを追加し、製品のpinned1.100は変えていない。prototype5testは通常/MIRIFLAGS=-Zmiri-strict-provenance双方成功（probe-tests-final.txt/probe-miri-final.txt）。全32flagbits、clone/COW、既知flags編集でrare共有を維持、thread mutation、panicking mutationでもArc復旧を検証した。Arc ownershipを一時的にguardへ移し、Dropで必ずCellへ戻す。
- F9: storage-only実測は132列×5086行（normal5000+43/alt43相当）×32で元24byte cell約498.44MiB、新16byte約334.53MiB。1個は16.08/10.94MiB。準備CPU ticksは32個で22/14だったが、これは行の初期化だけでterminal parse/load CPUではない。storage-probe.jsonにraw/PID/exit/hashを保存し、統合Sessionの成功として扱わない。prototypeを先に試した時点のartifact値であり、後のheader flags共有のrefinementは同じ16byteでも別source状態として保持する。

## 影響範囲
owned Cell/GridCell trait/access（約10実装file）とfacade view/test、owned audit/notices、semantic fixture/regression、計測器の新旧比較結果。VTE/parser/queryロジックは変更しない。プロトコル/Vue/拡張には影響しない。

## 実現性 / リスク
16byte案で内部のPSS改善目標を満たせる可能性があるが、統合実測で判定する。rare payload全体へflagsを移すとリンク付きのspace等でCOWが増えるため、lower31 flagsはCell headerに残し、元論理bit31だけpayloadへ保持するprototypeを検証した。None/Some(empty)とserde、restoreのextra保持、unknownbit31、panic/COW/drop、Send/Syncが重要。不明なpointerをserdeから復元してはならない。

## 実装アンカー
- A1: third_party/alacritty_terminal/src/term/cell.rs Cell/CellExtra/ResetDiscriminant/GridCell/LineLengthと新private storage module候補 — 所有/論理値/serde/デフォルト。
- A2: grid/mod.rs GridCell、grid/resize.rs flags_mut、grid/tests.rs usize、grid/storage.rs char — 値getter/更新の境界。
- A3: term/mod.rs write_at_cursor/restore_cursor/Attr/input、term/query.rs protected、term/search.rs/selection.rs/vi_mode.rs — field accessor結線。
- A4: crates/terminal/src/view.rs CellRef、tests/kernel_compat.rs — facade APIは保ちnative flags/色を観測。
- A5: 現work cell-semantics-baseline.json/serde-probe と kernel-baseline-tests132件、prototype Arc/guard — testの固定入力。正式fixtureへの配置はcodingで行う。
- A6: tools/perf/{reference_engine.mjs,terminal_engine_memory.py,engine_module_imports.mjs}、前work raw72trial/retainedCandidateArtifact — 同条件memory比較。旧candidate binaryは.aidev/tmpにSHA名で保持済み。
- A7: tools/compat/terminal/{kernel-sha256.json,kernel.patch}、third_party/alacritty_terminal/SODASHITSU.md、docs/terminal-core.md/migration台帳 — upstreamとの差/受入証跡。追加fileのupstream不在は/dev/nullとして監査する。

## 実装時の注意
union tagとlogical flagsを混同せず、private stateからしかpointerを作らない。手動Clone/Dropで1Cell=1Arc strong count、rare mutation中はguardが所有しborrowed Cellは外から使えない。共有payloadを&mutで直接書かずArc::make_mutを使う。knownflags編集はheaderだけでpayloadを複製しない。Colorはnative型のまま、serdeはsemantic helperだけを使う。現standalone kernel Cargo.lockはlocal git exclude、再現用をkernel-standalone.lockへ保存した。製品workspace lockと混同しない。

## design への申し送り
16byte/strict provenance/下位31flags local/bit31 rare/所有guardを基本案とする。safe enum24byte案は効果無し、12byteのexposed pointer案は追加packing/provenance負担のため今回は採らない。Cell module/結線/test/perfの小さい段階に分け、親正式性能は未判定を維持する。rare-heavy負荷のメモリ/parse costも比較しASCIIだけの利益を一般化しない。最終goalは統合32history PSS≤旧candidate0.70、全functional corpus/serde330/メモリ安全と負荷処理を実証すること。
