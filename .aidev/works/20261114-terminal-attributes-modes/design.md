# 仕様: 端末属性/modeのopt-in互換

## 概要 / 設計方針
有限Sessionのstate adapterにblink/overline、OSC8の論理underline、reverse-wrapを追加し、既知4caseと追加45caseで属性/modeの差を解消する。rootの原典/実crate直読、元85caseでの実製品baseline50一致/研究prototype80一致、および追加edgeの旧方式不一致を入力にする。full query/metadata/ANSI/live/PTY/UIへは接続しない。原典の画素や全hidden stateまで一致したと称さない。

vte0.15.0に任意hookを3つだけ追加、alacritty0.26.0に単調な`enable_xterm_compatibility()`を追加する。defaultは無効。既存のwidth/inactive/non-reflow hookを保持し、Session::newだけが新compatを明示的に有効にする。研究用のbool setterは正式APIへコピーせず、有効化後の中途無効化で属性が残る曖昧さを避ける。二重parser/セル別のside mapは採らない。

## 依拠する既存の事実
- research F2/F3/F4/F17、reference/InputHandler.ts:2510/AttributeData.ts:38,124,152: SGR5/25/53/55/21、URL由来isUnderlineとpublic style getterは同じではない。
- research F5/F6/F9/F11、reference/InputHandler.ts:765/948/softReset、CoreService.ts defaults/reset: BSのsoft-wrap/margin条件、CSI Dとの差、DECSTRによる登録解除。
- research F7/F15、InputHandler.ts:2898/2916とkernel restore_cursor_position: 原典はfg/bgを戻しextended attrsを保持し、pending-wrapをrestrictで解除する。
- research F19–F22 / referenceのerase helpersとnative grid/row.rs: 前行セルmarkerは原典の独立row isWrappedを代替できない。null/明示spaceの内容も区別が必要。
- research F8/F12/F14、固定vte src/ansi.rs Handler/attrs_from_sgr_parametersとprototype-vte.patch: 元APIにはoverline/DECSTR callbackが無く、色引数をiteratorで消費する。
- 前work docs/terminal-core.mdとcrates/terminal/src/lib.rs/view.rs: finite input/operations/cell budget、native replies64KiB1024件、owned projection8MiB、checkpoint private replay。変更しない。

## 対象範囲
- third_party/vte: source3file/Cargo/README/licenseを所有import。変更はansi.rsの3hook/呼出しだけ。root workspace excludeとalacritty manifestのpath依存を結線する。archive/hash/patchを記録。
- third_party/alacritty_terminalのterm/mod.rs/cell.rs/grid/{row,storage}.rsと監査記録。前の3hook以外の新差分を区別する。
- crates/terminal/src/lib.rs/view.rs、tests（default dispatch/属性/mode/checkpoint/limits）、terminal_smoke。
- tools/compat/terminalのattributes-modes.json（92case。元oracle.jsonの47caseも不変で保持）/known-differences/source manifest/採取、docsと親台帳。原典や稼働stateには書かない。

## インターフェース / データ構造
vte::ansi::Handlerに`fn xterm_sgr(&mut self, params: &[u16]) -> bool { false }`と`fn xterm_soft_reset(&mut self) {}`。SGR outer parameter loopの既存matchより前でhookがtrueならそのparameterを処理済みとしてcontinue。既存color処理のinner iteratorを変えず、色の数値をSGRに読み違えない。C0 LF/VT/FFには`fn xterm_c0_linefeed(&mut self) -> bool { false }`を呼び、falseなら元のlinefeed callbackへ、trueなら処理済みとする。ESC D/INDへはこのhookを呼ばない。CSI ! pだけsoft-reset hookへ。既定handlerは元と同じAttr/Mode dispatchとなる。新Attr enum variantは作らない。

kernel Cell Flagsをu32へ拡張してBLINK/OVERLINE/EXPLICIT_SPACEを追加、TermModeにREVERSE_WRAPのbitを追加。compat enabled boolの既定false、公開enableはtrueへの単調設定だけ。既存set_compatibility_width/readonly inactive/resize_with_reflowの既定動作を変えない。Cell sizeofは初期研究Linux ABIで24bytes。独立Row boolの固定metadataが追加されるためRow ABIも別途観測し、全OS/RSSを保証しない。

公開Attributesに`blink: bool`/`overline: bool`、`native_flags: u32`を提供する。native_flagsは診断値でwire/保存形式ではない。`underline`はnative underline flag群または保持するhyperlinkがある場合true。URLがあってもpublic getterの描画styleまで推測しない。View以外の入力APIや予算/poison/checkpoint形式は変更しない。

## 振る舞い
- opt-in SGR hookは空sliceならfalse。先頭値0は既存Attr::Resetへ、5はblink set、25clear、53overline set、55clear、21はDoubleUnderlineへ。subparamsを無視する原典のこれらの値を踏襲する。6はtrueを返さず既存BlinkFastを無視するので、元のblinkを解除もしない。その他は既存parserへ委譲する。
- blink/overlineはcursor template/通常代替/履歴cellの既存コピーに乗せる。EXPLICIT_SPACEは印字時のactual cellだけに付ける。追加のheap mapは作らない。既存SGR reset/erase/insert/deleteはnative処理を使い、92case比較で新flagsの扱いを確認する。
- cursor restoreではopt-in時だけcurrent template.extra（URI/underline extended attrs）を保持してsaved cursorを戻し、input_needs_wrapをfalseにする。既定native時は元の全cursor cloneのまま。復元cursorは原典_restrictCursorに合わせviewport/origin marginへclampする。
- private45のset/resetをopt-in時だけ扱う。grouped modeの他項目の処理を妨げず、既定時のUnknown45無視を維持する。
- opt-inかつreverse enabledのBS: pending-wrapならcolumnを減らさずpendingだけ解除、通常x>0ならx--。x0の場合はy>scrollTop/y<=scrollBottomでcurrent Rowのxterm_wrapped_from_previousがtrueのときだけ戻す。そのboolと補助的な前行末WRAPLINEをclearして前行末へ、末尾がwidth1で内容を持たないnull相当なら更に1列戻す。明示spaceはEXPLICIT_SPACE bitでnullと区別する。履歴やscroll region外へは戻らない。CSI Dは既存nativeのまま。
- Rowに独立boolを保持し、互換enable時だけwraplineで到達行をtrue、C0 newlineで原典と同じ非scrollの移動先をfalseへする。ESC D/indexは既存linefeedでこのboolを解除しない。Row new/from_vec/resetはfalse、clone/行移動/非reflow grow/shrinkは保持する。EL Rightはx0のみ解除、EL Allは解除、EL Left/ECHは保持。ED Belowはcurrentをx0時だけ解除して後続行をreset、Aboveはcurrent/先行行を解除しcurrent全幅消去なら次行も解除、Allはviewport全行を解除、Savedはhistoryを除くのみとし、DECALNは全行解除する。Row Eqにもboolを含め、serdeは既定falseをdefault/skipして既定native表現を維持する。
- write_at_cursorでcompat時に印字されたspaceだけEXPLICIT_SPACEを立てる。null blankとtab sentinelは内容なし、非space文字/明示space/結合文字は内容ありとして末尾判定する。既存cell reset/空白生成がbitを消す。新たなCellExtra allocationはしない。
- linefeed時はcompatのpending-wrapを解除し、LF/IND後に余分なwrapを発生させない。row wrap解除は上記newline側で行う。
- BSのdamageは旧/新cursorと影響する前行末だけ更新し、毎回全画面dirtyにしない。soft resetは全体dirtyでよい。
- BufferViewにwrapped_from_previous(line)を追加し、元のwrapped(line)（native前行末markerの診断）と区別する。canonical row boolをcheckpoint/split比較にも含める。
- opt-in DECSTRはcursorを移動せずcurrent/saved属性・charset・saved cursor・scroll regionを初期化し、origin/insert/application cursor/keypad/bracketed paste/focus/reverse-wrapを解除、wrap/show cursorを既定へ戻す。buffer/history/title/link済みcellは消さない。RISは既存reset_stateで新mode/flagsも解除され、compat enable設定は保持する。

## 比較 / 異常系 / 資源
92case×2profileでactive診断projectionの87caseを一致、query5caseはresponsesだけの既知差を維持する。既存47caseのinput/期待値は変更しない。sourceの追加bodyを改変せず採取scriptに新caseを足し、実blink/URI観測のassertと全byte再生成を検査する。split/checkpointは借用で観測する両buffer/history/cursor/mode/flags/URIを比較、checkpointの部分parserと応答排出も維持する。

新callbackはbufferやworkerを増やさない。Row boolとspace bitは固定metadataだけで、論理行数は2*rows+history（最大18192）で、これとは別に既存Storageが保持する未使用行cache（各grid最大1000行）とVec容量がある。Row metadataはそれらの行にも付くため、論理cell admissionを総allocation上限とは呼ばない。Flag拡張に伴うowned Attributesのmetadataは従来size_ofを使うprojection事前予算へ自動反映される。全admission/response poison/owned output capを再検査する。不正/unknown/multi/colon SGR、color値5/21/53/55、解除/保存pending/soft reset/reverse境界の追加fixtureを使う。未達をknown-differencesへ勝手に加えて成功扱いしない。

## ドメイン / テスト方針
Entityを作らずUUIDは不要。source/live/state不変更、Nodeは比較用だけ。VTE default handler traceとnative default/opt-inの実Term比較をテストし、既定側の意味を広げない。重要kernel/parser/facade taskはtaskcheck、fixture/docs/testのみはcross/final。fix-only負対照とexact bytes復旧を保存する。workspace checksと作業外worktreeの既存13smokeを実行。新しい入口は作らず既存--terminalを属性/modeまで拡張するので14本目は不要。OS/正式性能/未移植機能は未検証のまま記録する。

## 受け入れ基準との対応
- AC1: reference/source map hash、frozen original class、92case oracle/固定版を入力に全byte再採取一致をrootが確認する。
- AC2: 原典追加45caseと旧4case差を入力に実kernel/Sessionを比較し、新属性/URLの論理underline/reverse/解除/reset/保存を一致させる。
- AC3: 既存47caseを保持した92×2profileのsplit/checkpoint/native全buffer観測を検証。query5残差と他未成立を台帳へ戻す。
- AC4: pinned Git base/crate archive/原manifest/license/whole-byte prototype再生成/default traceを入力にowned patchと更新手順を記録する。
- AC5: workspace checks/負対照/外部13smoke、doccheck/重要taskcheck/cross/独立最終reviewを入力にlocal着地。親T3未完了を維持して次workへ継続する。
