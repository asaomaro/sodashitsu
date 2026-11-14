# 調査: Rust端末コアの採用比較

## 調査の問い
- Q1: Mirror/TUIの状態・履歴・snapshot・問い合わせの正確な契約は何か。
- Q2: 固定Rust候補でどこまで一致し、どの差にadapterが要るか。
- Q3: 原典と候補のUnicode幅/resize/reflow/通常と代替の状態をどう比較するか。
- Q4: 有限資源と同期/非同期の境界、OS/依存/配布制約は何か。

## 判明した事実
### F1: 原典/実行条件を固定
HEAD176b20258b2082fa92b70abebc07e08e3023caef、追跡変更なし。12fileのsha256はresearch-sources.json。Node26.13.1/TS5.9.3、server headless6.0.0/serialize0.14.0、TUI unicode11 addon0.9.0。package.jsonとcapture-terminal.mjsの実行値を根拠とする。稼働server/PTYは起動も操作もしていない。

### F2: Mirrorは非同期writeと複数の状態出力を持つ
Mirror.ts:35 interface / :76 XtermMirror / :162 write / :185 flush / :195 serialize / :200 bottomLines / :211 lastLogicalLines / :229 plainText / :247 historyAnsi。write callback後に状態反映、空write callbackは先行writeの完了待ち。pendingはUTF8 byte数、低水位256KiBでdrained listenersへ通知する。serializeはcols/rows/text。plainText/historyAnsiはnormal、bottom/logicalはactiveを読む。logicalはwrappedを結合して末尾空行を除く。historyAnsiはnormal末尾非空まででalt/modes/末尾cursor合わせを除外する。

### F3: 応答/metadataはheadless本体と独自handlerの両方
Mirror.ts:97constructor、:297handlePixelSizeQuery、:310handleColorQuery、:330handlePaletteQuery、:356appearance、:370mode2031等。headless onDataのDA/CPR/DECRQM/DECRQSSに、OSC4/10/11/12、CSI14t/16t、?996n/?2031h/lを加える。色は問い合わせ時のpalette、明暗は現在appearanceを読む。grouped private modesを他modeと共存させるため独自handlerはfalseで本体へ委譲。cellPixels.tsのCELL_PIXELSは9×17、window sizeは各辺min1×それぞれのpx。OSCタイトル/進捗/cwdは別途保持、parseOsc7/9とsanitizeOscはMirror.ts末尾。原典33caseのexact応答はevidence/terminal-oracle.jsonで採取した。

### F4: TUIの責務はMirrorと同じではない
PaneTerminal.ts:53constructorはheadlessへunicode11 addonを読みactiveVersion11にする。Mirror.ts constructorにはそのaddonがない。PaneTerminal.snapshot:163はresize→RIS+text、output:169はInlineImageFilter経由、resizeAfterWrites:260は先行write後にresize。問い合わせ応答onDataをserverへ接続しない（classコメント）。cursor/mouse tracking、OSC8 cellのURI、画像marker/消去はTUI側の追加責務。今回は境界を調べ、TUI/画像UIの移植済みとはしない。

### F5: 寸法/保存量の既存上限
protocol/terminalLimits.ts:10以降は各辺1..4096、面積1,000,000cells。clampはNaN1/+Inf4096、切捨て、面積超過時は幅を維持して行を減らす。Mirror.resize自身はmin1だけなので、外側schemaと分けて考える。historyAnsi.ts:7は保存ANSIのpane上限2MiB、sanitize/truncateはMirror serializerとは別責務。TerminalHost.ts:90の16MiBは入力backlogで、端末state全体のallocation上限ではない。

### F6: 原典のsnapshotでも全状態が常に再現するわけではない
rootのcapture-terminal.mjsはMirror class/helper/必要constをASTからbody不変で抽出し、export prefix除去とTS消去だけで実headless/serializeへ接続する。33caseでstate/cells/attrs/modes/public text/query/snapshot/history/replayを採取した。origin caseだけstateと原典snapshot再投入stateが一致しない（他32caseは今回observerの範囲で一致）。これは候補不具合と取り違えず、差分を追加分析する。OSC8 URLなどobserverの追加が必要な項目はまだ未捕捉。fixtureの再採取/拡張も未完了。

### F7: 候補の固定版/依存
cargo infoとダウンロードcrateのCargo.toml（manifest/archive shaはresearch-sources.json）を確認。alacritty_terminal0.26.0はApache2.0、MSRV1.85.0、既定serde、vte0.15.0 std+ansi/unicode-width0.2.0に依存し、PTY/event-loop関連の依存もmanifestに含む。vt1000.18.1はMIT、MSRV1.85、既定std、vte0.15.0/unicode-width0.2.2/itoaへ依存。どちらもworkspace Rust1.100の指定より低いMSRVだが、全依存の解決/ビルド成立はこれから採用probeで確認する。

公式APIは[alacritty crate](https://docs.rs/alacritty_terminal/0.26.0/alacritty_terminal/)、[Term](https://docs.rs/alacritty_terminal/0.26.0/alacritty_terminal/term/struct.Term.html)、[vt100](https://docs.rs/vt100/latest/vt100/)を2026-11-14に閲覧。alacrittyはTerm/Grid/vte、Termのgrid/mode/resize等、vt100はParser/Screen/Callbacksとformatted/diffを公開する。API存在だけでxterm互換とは扱わない。

## 影響範囲
予定は新crates/terminal、fixture/採取/standalone smokeとworkspace/docの結線。PTY/server/Vue/TUI/既存live/sourceは変更しない。具体対象は候補probe後のdesign/tasksで確定する。

## 実現性 / リスク
最終47caseのnative比較ではalacritty31/47、vt10028/47。width6/寸法/非reflowのopt-in hookを加えた研究用alacrittyは38/47。これはvisible glyph/width/cursor、2 input modes、alternate、列挙属性、links、responsesだけのprojectionで、全履歴やserializerの適合率ではない。残り9caseはattributes/osc8-link/overlineの属性、queries/unanswered/pixel/color/appearanceの応答、reverse-wrap。rawはevidence/native-baseline-full.jsonとkernel-probe.json。vt100 native formatterの原典再投入は29/47一致（native-replay.json）。この結果だけで全端末を置換できない。

## 実装アンカー（調査中、末尾行番号は最終化前に再確認）
- A1: 原典server/src/terminal/Mirror.ts XtermMirror / interface / helper群。
- A2: 原典tui/src/term/PaneTerminal.ts constructor/snapshot/output/resizeAfterWrites/hyperlinkAt。
- A3: 原典protocol/src/terminalLimits.ts、theme.ts、server terminal/cellPixels.ts/historyAnsi.ts。
- A4: 本work capture-terminal.mjs / evidence/terminal-oracle.json。rootだけが原典bodyと期待値を照合する。
- A5: Cargo registry alacritty_terminal0.26.0 src/term/mod.rs/event.rs/grid、vt1000.18.1 src/parser.rs/screen.rs/callbacks.rs。archive hashはresearch-sources.json。
- A6: 新crates/terminalの具体API/ファイルは未特定。候補probeとdesignで定める。

## 実装時の注意
- 原典snapshotの欠落とRustの退行、Mirror/TUIの異なるwidth providerを混同しない。
- TS採取wrapperの初回にDRAIN_LOW_WATERMARK constが不足して停止した。依存constもASTから抽出して修正し、原典bodyを期待値に合わせて書き換えていない。
- 下位VT parserの成功だけで、履歴/再接続/画像/問い合わせ/UI全体を完成扱いにしない。

## designへの申し送り
- alacrittyは現状の公開APIだけではwidth6/11・非reflow・inactive観測を補えないが、所有コピーの3つのopt-in hookで基本geometryの相違を減らせた。最終採否/保守単位/公開境界はdesignで決める。
- 原典47case/34path caseを全byte再生成して一致。evidence/oracle-regeneration.jsonに1123819bytes/SHA256を記録。全コードポイント幅表は2profile固定。generatorを再実行してowned hookと一致、変更した1file以外の22Rustsourceが一致（kernel-probe-source.json/patch）。
- 再接続用ANSI serializer、metadata/query互換、画像/TUI全体、PTY、OS実機は後続で満たす必要がある。本workでは限定したstate adapterのみを受け入れ、parent T3は開けたままにする。限定を隠した製品結線を禁止する。
- vte stdのOSC/結合文字などが自然に有限になるとは言えない。連続live採用前に別途総資源制御が必要。最初のadapterはfinite input sessionを明示し、batch/replay境界で全入力予算を先に検査する設計が可能。製品の無期限live sessionと同一視しない。
- 原典snapshotのorigin cursor差は既存欠落として保持し、今回wire serializerを実装しない。後続wire workで差と意図を明示し、画面状態を保つための処理を検討する。

## 追加調査（採用未決定）
- F8: research専用probe（probe/Cargo.tomlは独立workspace、production workspaceを変更しない）は両候補を固定版でビルドし、33caseのvisible glyph/width/cursor/input modes/alternateだけを比較した。null cellと明示spaceはこのprojectionだけ同じspaceへ正規化。両候補29/33一致。属性/履歴/serializer/OSC補完を含む全面互換率ではない。rawはevidence/native-baseline.json、ビルドログはprobe-build.txt。
- F9: alacritty差分はtabs-cr-bs（gridにtab文字を保持する差）、emoji/zwj（cursor/cells）、resize-reflow。vt100差分はalt（開始cursor）、emoji/zwj/variation。縮小→拡大caseでは原典は行を切詰めて保ち、vt100の今回projectionが一致、alacrittyはreflowして異なる。一般的にどちらが優れるという採否はまだ決めない。
- F10: 原典Mirrorのunicode.activeVersionは6、TUI constructorの元の2初期化statementを適用したwidth-only観測は11。emoji caseのcursorXはMirror5/TUI幅7、zwjはMirror4/TUI幅7。width-only観測はTUI全体の画像filter/snapshot lifecycle/応答forwardを再現するものではない。原典hyperlinkAt method bodyも抽出し、active cellのURIをobserverへ追加した。
- F11: originの原典snapshotは`\r\nA\x1b[?6h`、再投入後の文字は保たれてもcursorが(1,1)→(0,0)になる。モード設定の後にcursorを復元しないという旧serializerの結果で、Rust退行と混同しない。どう扱うかはdesignで明示する。
- F12: alacrittyのTerm::swap_alt（term/mod.rs:716）は単なるreadではなくsaved cursor/alt内容/keyboard stack/selectionを変更するので、inactive buffer観測に安易に使えない。Termのinactive_gridはprivateで、Grid/Cellは公開。vt100のScreenはCloneで通常/代替gridを内部保持し、Parser::screen_mutとcopyしたScreenによる別parserの観測を検討できるが、実証は未了。いずれもprivate stateのunsafe読取りは採らない。
- F13: 両候補とも文字幅はunicode-widthを使い、Mirror6/TUI11の任意providerを公開引数として受け取るAPIは今回のsourceでは見付かっていない（alacritty term/mod.rsのHandler::input、vt100 screen.rs:850 calculate_width）。alacrittyのvte::ansi::Handler::input等を包めること、vt100 Callbacksは未実装OSC/CSI等へ呼ばれることは確認したが、完全補完の成立は未検証。属性/リンク/serializeも含めAPIの不足を次に調べる。

- F14: observerを属性/activeリンクへ拡張し36caseへ増やした。両候補には属性の未保持/未公開、vt100にはhyperlink/低index色mode/色付きwide continuation等の差が見つかった。追加rawはevidence/native-baseline-full.json。probeは未保持flagをfalse/nullで報告して差を可視化し、互換adapterとして成功を偽装していない。underline style/color等はまだobserverで捕捉していない。
- F15: requested cols1は原典Mirrorではeffective cols2へ変わる。native alacrittyを直接cols1でCJK入力するとpanicしたが、これは原典と同じ寸法正規化をまだ掛けていないbaselineであり、そのまま製品退行とは呼ばない。vt100はcols1をそのまま保持しwide文字を落とす。両者の候補adapterに寸法の互換補完が必要。rawはprobe-one-column-panic.txtとfull比較のpanic項目。
- F16: rootは原典width provider6/11へ全1,114,112 codepointsを各々問い合わせ、width0/1/2の連続run309/888を固定採取した（evidence/widths.json、capture-widths.mjs）。privateのcore.unicodeServiceを観測する採取用経路であり製品APIには使わない。scalar幅の表で、grapheme/rendering完全互換の証明ではない。

- F17: native応答も比較へ加え、alacrittyはquery/unanswered/pixel/color/appearance、vt100はquery/pixel/color/appearanceで原典との差を確認した。vt100既定Callbacksは応答を自動で書かず、alacrittyはPtyWrite以外のrenderer eventの処理も必要。既定出力をそのまま転送すると未応答にすべき問い合わせへ答える場合もある。
- F18: vt100 builtin state_formattedを寸法つきで原典Mirrorへ再投入した初期36caseでは25caseが今回observer内で一致し、history/attrs/modes/alt/links等に差。初回assessorはresize後も入力時の寸法を使っていたためcandidateの最終dimensionsへ直し、dataの差とharnessの差を分離した（evidence/native-replay.json）。現corpusは追加8caseを含む44caseで再実行済み。これらはadoption可否の材料でproduction serializerとして採用していない。
- F19: 追加caseでvt100はIRMの既存文字へのinsert-writeとDECAWM無効のwrap-disabledが不一致、両候補ともreverse-wrapが不一致、alacrittyはwidth-growthのresizeも不一致。candidateの低メモリ/少依存だけでcore機能を落とさない。vt100 Cellは最大22bytesの固定content（cell.rs:4/append）で長い結合文字の挙動も調べる必要がある。
- F20: native layoutの測定値（sizeofのみ、heap/RSSではない）はalacritty Cell24bytes、vt100 Cell32bytes。alacrittyのvte ansi Processorはsync bufferを2MiB capacityで作り、std vte parserのOSCはVecへpushして自身の明示maxを持たない（vte0.15.0 ansi.rs:39/263、lib.rs:55/542）。無制限OSCを通さず、外側で有限性を保証する設計が必要。capacity/仮想memoryと物理RSSを混同しない。
- F21: server/config.tsのDEFAULTSはscrollback5000、上限10000。parseScrollbackは非負整数を検証して10000へclamp。watchのscrollbackLines非負schema（protocol/messages.ts:207）とは別で、core所有履歴の入力はserver configから来る。

## 最終化注記
F8〜F21は観測を増やした順の記録であり、33/36/44caseは当時の観測数。最終値は上の47case・34path caseとevidence/oracle-regeneration.json。F7の候補buildはprobe/Cargo.lockで成功済み。F6のOSC8は後にF10で捕捉済み。inactive read hookの原典照合/生成一致を確認済みだがfull history snapshot互換は未成立。Windows/macOSは未検証。セルsizeofはRSSではなく、製品の資源削減率は未計測。
