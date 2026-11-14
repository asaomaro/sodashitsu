# 仕様: 端末属性/modeのopt-in互換

## 概要 / 設計方針
有限Sessionのstate adapterにblink/overline、OSC8の論理underline、reverse-wrapを追加し、既知4caseと追加38caseで属性/modeの差を解消する。rootの原典/実crate直読、実製品baseline50/85と研究prototype80/85を入力にする。full query/metadata/ANSI/live/PTY/UIへは接続しない。原典の画素や全hidden stateまで一致したと称さない。

vte0.15.0に任意hookを2つだけ追加、alacritty0.26.0に単調な`enable_xterm_compatibility()`を追加する。defaultは無効。既存のwidth/inactive/non-reflow hookを保持し、Session::newだけが新compatを明示的に有効にする。研究用のbool setterは正式APIへコピーせず、有効化後の中途無効化で属性が残る曖昧さを避ける。二重parser/セル別のside mapは採らない。

## 依拠する既存の事実
- research F2/F3/F4/F17、reference/InputHandler.ts:2510/AttributeData.ts:38,124,152: SGR5/25/53/55/21、URL由来isUnderlineとpublic style getterは同じではない。
- research F5/F6/F9/F11、reference/InputHandler.ts:765/948/softReset、CoreService.ts defaults/reset: BSのsoft-wrap/margin条件、CSI Dとの差、DECSTRによる登録解除。
- research F7/F15、InputHandler.ts:2898/2916とkernel restore_cursor_position: 原典はfg/bgを戻しextended attrsを保持し、pending-wrapをrestrictで解除する。
- research F8/F12/F14、固定vte src/ansi.rs Handler/attrs_from_sgr_parametersとprototype-vte.patch: 元APIにはoverline/DECSTR callbackが無く、色引数をiteratorで消費する。
- 前work docs/terminal-core.mdとcrates/terminal/src/lib.rs/view.rs: finite input/operations/cell budget、native replies64KiB1024件、owned projection8MiB、checkpoint private replay。変更しない。

## 対象範囲
- third_party/vte: source3file/Cargo/README/licenseを所有import。変更はansi.rsの2hook/呼出しだけ。root workspace excludeとalacritty manifestのpath依存を結線する。archive/hash/patchを記録。
- third_party/alacritty_terminalのterm/mod.rs/cell.rsと監査記録。前の3hook以外の新差分を区別する。
- crates/terminal/src/lib.rs/view.rs、tests（default dispatch/属性/mode/checkpoint/limits）、terminal_smoke。
- tools/compat/terminalのattributes-modes.json（85case。元oracle.jsonの47caseも不変で保持）/known-differences/source manifest/採取、docsと親台帳。原典や稼働stateには書かない。

## インターフェース / データ構造
vte::ansi::Handlerに`fn xterm_sgr(&mut self, params: &[u16]) -> bool { false }`と`fn xterm_soft_reset(&mut self) {}`。SGR outer parameter loopの既存matchより前でhookがtrueならそのparameterを処理済みとしてcontinue。既存color処理のinner iteratorを変えず、色の数値をSGRに読み違えない。CSI ! pだけsoft-reset hookへ。既定handlerは元と同じAttr/Mode dispatchとなる。新Attr enum variantは作らない。

kernel Cell Flagsをu32へ拡張してBLINK/OVERLINEを追加、TermModeにREVERSE_WRAPのbitを追加。compat enabled boolの既定false、公開enableはtrueへの単調設定だけ。既存set_compatibility_width/readonly inactive/resize_with_reflowの既定動作を変えない。Cell sizeofは研究Linux ABIで24bytesのまま、全OS/RSSを保証しない。

公開Attributesに`blink: bool`/`overline: bool`、`native_flags: u32`を提供する。native_flagsは診断値でwire/保存形式ではない。`underline`はnative underline flag群または保持するhyperlinkがある場合true。URLがあってもpublic getterの描画styleまで推測しない。View以外の入力APIや予算/poison/checkpoint形式は変更しない。

## 振る舞い
- opt-in SGR hookは空sliceならfalse。先頭値0は既存Attr::Resetへ、5はblink set、25clear、53overline set、55clear、21はDoubleUnderlineへ。subparamsを無視する原典のこれらの値を踏襲する。6はtrueを返さず既存BlinkFastを無視するので、元のblinkを解除もしない。その他は既存parserへ委譲する。
- 新flagsはcursor template/通常代替/履歴cellの既存コピーに乗せる。追加のheap mapは作らない。既存SGR reset/erase/insert/deleteはnative処理を使い、85case比較で新flagsの扱いを確認する。
- cursor restoreではopt-in時だけcurrent template.extra（URI/underline extended attrs）を保持してsaved cursorを戻し、input_needs_wrapをfalseにする。既定native時は元の全cursor cloneのまま。resize後も範囲外cursorを作らない既存処理を保持する。
- private45のset/resetをopt-in時だけ扱う。grouped modeの他項目の処理を妨げず、既定時のUnknown45無視を維持する。
- opt-inかつreverse enabledのBS: pending-wrapならcolumnを減らさずpendingだけ解除、通常x>0ならx--。x0の場合はy>scrollTop/y<=scrollBottomでnative前行末のWRAPLINEがあるときだけ戻す。そのflagをclearし前行末へ、LEADING_WIDE_CHAR_SPACERなら更に1列戻す。履歴やscroll region外へは戻らない。CSI Dは既存nativeのまま。
- BSのdamageは旧/新cursorと影響する前行末だけ更新し、毎回全画面dirtyにしない。soft resetは全体dirtyでよい。
- opt-in DECSTRはcursorを移動せずcurrent/saved属性・charset・saved cursor・scroll regionを初期化し、origin/insert/application cursor/keypad/bracketed paste/focus/reverse-wrapを解除、wrap/show cursorを既定へ戻す。buffer/history/title/link済みcellは消さない。RISは既存reset_stateで新mode/flagsも解除され、compat enable設定は保持する。

## 比較 / 異常系 / 資源
85case×2profileでactive診断projectionの80caseを一致、query5caseはresponsesだけの既知差を維持する。既存47caseのinput/期待値は変更しない。sourceの追加bodyを改変せず採取scriptに新caseを足し、実blink/URI観測のassertと全byte再生成を検査する。split/checkpointは借用で観測する両buffer/history/cursor/mode/flags/URIを比較、checkpointの部分parserと応答排出も維持する。

新callbackはbufferやworkerを増やさない。Flag拡張に伴うowned Attributesのmetadataは従来size_ofを使うprojection事前予算へ自動反映される。全admission/response poison/owned output capを再検査する。不正/unknown/multi/colon SGR、color値5/21/53/55、解除/保存pending/soft reset/reverse境界の追加fixtureを使う。未達をknown-differencesへ勝手に加えて成功扱いしない。

## ドメイン / テスト方針
Entityを作らずUUIDは不要。source/live/state不変更、Nodeは比較用だけ。VTE default handler traceとnative default/opt-inの実Term比較をテストし、既定側の意味を広げない。重要kernel/parser/facade taskはtaskcheck、fixture/docs/testのみはcross/final。fix-only負対照とexact bytes復旧を保存する。workspace checksと作業外worktreeの既存13smokeを実行。新しい入口は作らず既存--terminalを属性/modeまで拡張するので14本目は不要。OS/正式性能/未移植機能は未検証のまま記録する。

## 受け入れ基準との対応
- AC1: reference/source map hash、frozen original class、85case oracle/固定版を入力に全byte再採取一致をrootが確認する。
- AC2: 原典追加38caseと旧4case差を入力に実kernel/Sessionを比較し、新属性/URLの論理underline/reverse/解除/reset/保存を一致させる。
- AC3: 既存47caseを保持した85×2profileのsplit/checkpoint/native全buffer観測を検証。query5残差と他未成立を台帳へ戻す。
- AC4: pinned Git base/crate archive/原manifest/license/whole-byte prototype再生成/default traceを入力にowned patchと更新手順を記録する。
- AC5: workspace checks/負対照/外部13smoke、doccheck/重要taskcheck/cross/独立最終reviewを入力にlocal着地。親T3未完了を維持して次workへ継続する。
