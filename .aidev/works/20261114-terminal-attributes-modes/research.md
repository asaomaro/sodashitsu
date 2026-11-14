# 調査: 端末属性とreverse-wrap

現在のcorpusは91case。F13–F18はoracle-85.jsonに対応する初期試作の履歴であり、F19以降のRow状態修正後の達成値ではない。

## 調査の問い
Q1 原典のSGR/URL下線/保存復元。Q2 mode45/BS/CUB/margin。Q3 最小のparser/kernel補完と資源/依存。

## 判明した事実
- F1: 前段kernel-probeでattributesはblink、osc8-linkはunderline、overlineはoverline、reverse-wrapはcursor/cellsが相違。rootがrawの最初の差を再確認。
- F2: original bundle source mapのInputHandler.ts/AttributeData.ts/Buffer.ts/BufferLine.ts/Constants.tsを無改変でreference/へ抽出。bundle/map/各file SHAはreference/sources.json。最初の抽出はConstants.tsがparser/bufferの2件に一致して停止したため、buffer/へ限定して再抽出した。rootが下記該当methodを直読。
- F3: InputHandler.ts:2510 charAttributesは5だけblinkをset、25clear。6はbranchが無く無視。53overline set/55clear、0は_processSGR0、38/48/58は_extractColorで引数を消費する。SGRの色値53等をoverlineに誤解しない。
- F4: AttributeData.ts:38 isUnderlineはextended.underlineStyleがNONE以外ならtrue。ExtendedAttrs.underlineStyle:152はurlIdがあればDASHEDを返す。リンクは明示SGR underline解除でもunderline観測がtrueになり得る。
- F5: InputHandler.ts:765 backspaceはmode45がfalseならrestrict cursor後にx--。trueならpending-wrap x=colsを許し、x0/y>scrollTop/y<=scrollBottom/現在line.isWrappedの場合だけ前行へ戻す。戻したlineのisWrappedをfalseにし、前行末がwidth1かつ無内容ならもう1列戻す。scrollbackへは入らない。
- F6: InputHandler.ts:948 cursorBackward（CSI D）は_moveCursorだけで、BSと同じreverse-wrapではない。private45のset/resetは:1915/:2154近辺。softReset:2720はcoreService.resetを呼ぶ（reverse-wrap既定の確認は未了）。
- F7: InputHandler.ts:2898/2916 saved cursorはfg/bgを保存復元するがextended attrsを保存復元していない。link等のextended stateはnativeのcursor template全Cloneと差が出る可能性がある。追加fixtureで確認する。
- F8: vte0.15 ansi.rs:1844/1845/1853は5→BlinkSlow、6→BlinkFast、25→CancelBlink。53/55のAttrは今回sourceで存在せず、Termはblinkを保持しない。API補完案は調査中でまだ採用していない。

## 実装アンカー
- A1 reference/InputHandler.ts backspace/charAttributes/private modes/saveCursor/restoreCursor、AttributeData.ts isUnderline/ExtendedAttrs。
- A2 third_party/alacritty_terminal/src/term/mod.rs Handler::terminal_attribute/backspace/set_private_mode/reset_state/restore_cursor_position、term/cell.rs Flags/CellExtra/GridCell::reset。
- A3 cargo registry vte0.15.0 src/ansi.rs Attr/Handler/SGR dispatch。版固定とlicense/追加差分はこれから確認。
- A4 capture.mjs: original AST body抽出を前workから維持し、追加35caseを定義。既存47と合わせ82case予定、採取/再生成確認前。

## designへの申し送り
まだ候補補完/追加corpus/資源とnative既定維持を調査中。採用判断はdesignで行う。親T3の完成やlive接続とはしない。

採取harness注意: rootがescaped diagnosticの表示を誤読して追加caseの二重backslashを一度減らしたが、最初のESC scalarは27であり初回SGRは正しかった。減らした結果STの表現が壊れることを確認し、STを適切なJS表記へ戻した。blinkの実属性とlink URI/文字/下線を採取script内でassertして、文字列の見た目だけで制御列を判断しないようにした。この中間の誤採取は互換証拠として用いない。

- F9: 原典CoreService.ts:17 DEFAULT_DEC_PRIVATE_MODESはreverseWraparound false、resetはそのcloneへ戻す。従ってDECSTR/RISによる登録解除をfixtureに含める。
- F10: 補正済み82caseの実Session baselineはMirror6/Replica11とも50一致、32残差（query5と本work属性/mode27）。link-saved-currentはattrsに加えてlinksにも差。native restore_cursor_positionは全cursor template clone、原典はfg/bgだけを戻すことと整合する。
- F11: alacritty backspace:1411はcol>0でcol--してwrap_pendingをclearする。mode45/soft-wrap条件を持たない。pending-wrap時も原典mode45有効のBSと差が出る。WRAPLINEは前行末flagであり原典の現在行isWrappedと同じindexではない。
- F12: vte0.15.0のmanifestはApache-2.0 OR MIT、MSRV1.62.1、ansiはlog/cursor-icon/bitflags。SGR21→CancelBoldは原典のDoubleUnderlineと異なるので追加caseを83件目として採取する。既存bold/underlineへ退行を入れず新属性との組合せを確認する。

## 初期85caseの観測 / 実現性
- F13: 初期85case（既存47+追加38）×Mirror6/Replica11。実製品core d7cd8e1のbaselineは各50一致、研究用owned prototypeは各80一致、残る5caseはquery/unanswered/pixel/color/appearanceのresponsesだけ。baseline.pyはpinned製品commitのclean worktreeを要求する。prototypeは本番の置換や全面互換の証拠ではない。
- F14: prototypeはvte Handlerの既定falseなSGR callbackと既定no-opなsoft-reset callbackの2hook。既存SGR/color解析のiteratorを再利用し、color引数へ属性を誤適用しない。rootは最初3callback案を試したが、colon付きSGRとSGR0/21を扱える1つの任意SGR hookへ整理して再実行した（prototype-vte.patch）。
- F15: alacritty側のopt-in属性/mode、Flags u32のblink/overline、reverse-wrap、DECSTR、cursor復元時のcurrent extended attrs保持とpending-wrap解除で最終85caseの対象差を解消。独自差分はprototype-alacritty_terminal.patch。既定native behavior/明示opt-inを実Termで検査（prototype-defaults.txt）。Cell sizeofはLinux実行環境で24bytesのまま。heap/RSS/他OS ABIや正式性能の保証ではない。
- F16: prototype generatorはbase d7cd8e1のgit objectから元terminal/kernelを読み、registryの固定vte0.15.0からowned copyを作る。既存/protected出力を拒否する。別tempで再生成して全file byte一致。oracleも再採取して全byte一致、既存47caseは同じまま（prototype-regeneration.json）。root product/source/liveへの変更なし。
- F17: 原典link cellは実測でisUnderline=1、getUnderlineStyle=0、extended.underlineStyle=5だった。AttributeData.ts:124のgetUnderlineStyleはfg UNDERLINE bitで制限されるためで、extended DASHEDだけから画素の描画styleを断定しない。本workは既存observerのisUnderline真偽を互換にし、描画全体は未検証のまま。
- F18: vteの新hookはstateful bufferを追加しない。Flags u32は固定cell内のbit、既存finite cumulative input/operation/response/output予算を維持できる。実装時はnative_flagsの型とowned metadata sizeの検査も同期させる。rootはdocs.rsの固定版API URLも試したが取得できず、実際の固定crate primary code/manifestと実行で確認した（research-dependencies.json）。

## 実装時の注意 / 未成立
- 原典のSGR6は無視、SGR21はdouble underline。public/native enumの意味を無根拠に揃えない。
- 原典BSのreverse条件とCSI Dは別。原典の現在行isWrappedとnativeの前行末WRAPLINEはindexが異なる。復帰時はnative側の前行flagをclearし、wide leading spacerを考慮する。
- sourceの保存cursorはfg/bgだけ戻し、extended attrsはcurrentを保つ。pending-wrapはrestore時のrestrictで解除される。URI・colon色/SGR・保存pendingの追加caseを落とさない。
- prototype生成過程に型推論/文字escapeのcompile不備を直したが、最終再生成と実行が一致。研究prototypeだけの修正で製品差分ではない。
- 新SIGR/soft reset以外のquery/metadata/ANSI/history serializer、連続live資源制御、画像/UI/PTY/OS実機は未成立。80/85はactive診断projectionの範囲。

## designへの申し送り（確定）
既定native behaviorを保つopt-in補完を設計できる。公開層はblink/overline/論理underlineを追加しnative_flagsのu32を明示、rootの有限Session/各上限を維持する。source patch/固定依存/全byte再生成/既知5残差を台帳化する。試作の全画面damageをそのまま使う必要はなく、BSの実装は影響cursor/行のdirty更新で済ませる。新VTE importは3source+manifest/licenseで独立監査できる規模。技術的採否/正式APIとタスク分割はdesignへ回す。

実装時追補: rootがreference/InputHandler.ts:861 _restrictCursorを再直読し、保存復元後のcursorをviewport/origin marginへclampすることを明記。SGRの全color format（例えばcolon-indexed）は本85caseで全面検証したとは扱わず、query/ANSI serializerの後続でさらに照合する。既存color iteratorの引数消費は本workで維持する。

## Codingで検出した行状態の不変条件
- F19: T3 root自己点検で原典へ前行末erase/space上書き/全行clearを追加投入したところ、研究用旧prototypeも実production T3 kernelもcursor/cellsが不一致。edge-prototype.json/negative-wrap-row-before.txt。元の85caseで成功しても、WRAPLINE cell flagと原典の行isWrappedは同じ寿命ではなかった。
- F20: 原典InputHandler.ts:1147/1165/1289は行wrapをcurrent rowの独立状態として扱う。前行のcellを消す/上書きしても次行のisWrappedは残る。Row単位のboolが必要。source buffer cellではnull charsと明示spaceが異なり、末尾のBS判定で使われる。既存nativeはどちらもc=' 'になり得るため、固定bitで明示spaceを区別する必要がある。
- F21: native grid/row.rs Row::new/from_vec/resetが初期化境界。Rowのclone/回転/移動へboolを乗せれば、別mapを作らず履歴/resizeの状態を運べる。原典sourceはC0 LFで新しい行のisWrappedを解除するが、ESC D/indexは解除しない（InputHandler.ts:714/3265）。nativeではnewlineとlinefeedを区別して更新する。
- F22: 行末erase/space上書き/前行全clearの3caseに、width resize/現在行erase/明示LFの3caseを加えて最終91caseへ拡張する。既知query5caseを除く86case一致を正式受入目標とする。既存47caseは不変。以前の85case/80一致は初期試作の履歴で、最終達成値として使わない。

- F23: 実装時、VTE ansi.rs:1306 executeをrootが直読し、C0 LF/VT/FFがlinefeedでありnewlineではないと確認。初期F21のnative newline区別の想定を訂正する。任意C0 hook（default false）を追加してINDを区別する。negative-wrap-lf-before.txtは実testの失敗。
