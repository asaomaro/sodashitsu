# 設計: native parser/kernel/facade

## 方針 / 根拠
research A1–A9でrootがpinned VTE0.15/alacritty0.26 sourceとVT/OSC/appearance一次資料を照合した。旧opt-in/xterm Params/Mirror callbacks/状態分岐とJS文字列/path再現を削除し、通常native parser/state/eventへ直接更新する。旧型alias/bridge/旧形readerなし。codeの動作切替と未使用artifact包括削除を分け、後者は次leaf。現在の有限Sessionをlive paneへつながない。

## Parser / controlの完了所有
VTEはpinned native lib.rs/ansi.rsを出発点とし、単一Params/通常UTF8 byte経路を使う。xterm_params.rsとnew_xterm/opt-in hooksを削除する。Unicode文字としてdecodeしたC1を再びESCへ変換しない。native Paramsの有界u16/main/sub構造はそのまま使う。

OSCはstdで最大64KiB、非stdは既存const容量を用い、追加前に検査する。parameterは最大16fieldsで、超過は全messageを破棄し部分dispatchしない。OSCがESCで終わりかけた時は有限pending stateで次byteを待ち、ESC-backslashで完了した時だけdispatchする。BELは即完了、CAN/SUB/不正ESCは破棄。overflowも終端まで捨てて次の正常列へ回復する。bufferはこの操作の所有で、途中write/checkpointに跨って保持する。

DCSは通常hook/put/unhookを使用し、DECRQSSだけProcessorStateに最大16ASCIIbytesのkeyを保持する。ESC/ST完了と取消をparser側で区別し、取消時はgeneric cancel通知でANSI stateを消す。旧raw DCS/UTF16のadapterは流用しない。small unknown status keyはfailure response、body上限/不正/cancelは無応答。header不正や他DCSは無視しhost操作を起こさない。

## Native kernel state / Cell
Termはpinned native実装を基本とし、compact Cellのfg/bg/flags/extra accessor・共有cloneだけを機械的に適用する。Cell/storageのprovenance/COW/clone/drop/unwindを変更しない。Rowのsafe Vec swapも保持し、upstreamの固定size swapを戻さない。

compatibility_extensions/mirror_queries/term/query.rsを削除。xterm独立wrapped_from_previous/EXPLICIT_SPACE/未完了protected markerを除去し、通常WRAPLINE・cursor save/restore・erase・SGR・resetへ。blink/overlineは通常SGR5/6/25/53/55として保持する。reverse-wrap45も通常modeとしてnative WRAPLINEを根拠に動かし、独立xterm row stateやpending virtual-xの再現を持たない。Session.resizeはnative通常reflowへ直接更新する。

native titleは最大4096UTF8bytes・controlなしで受け付ける。title stackは32件に制限、keyboard stackも32件へ分ける。空白をJS trimで削らず、未知/不正値を部分採用しない。通常のtitle push/pop/resetをnative eventへ伝える。

## 通常query / typed event
DA/DSR/CPR/DECRQMと通常mouse/bracketed-paste等の報告はnative Term stateから応答する。旧xterm versionや固定capabilityを偽装しない。Private CPR/色scheme/16t等のnative不足分は通常Handler/Eventとして追加する。

DECRQSSは実装するSGR・scroll-region・cursor-styleを現在stateから生成し、未対応keyにはDCS0$rを返す。SGRはforeground/background/underline色、強調/下線style/blink/inverse/hidden/strike/overlineを反映し、linkをSGR underlineに読み替えない。modeや属性を表せない場合は成功文字列を捏造しない。

native Event::PtyWrite/Title/ResetTitle/ColorRequest/TextAreaSizeRequestと、新しい通常のCwd/Progress/CellSizeQuery/ColorSchemeQuery/TerminalResetイベントを使う。EventListener::send_mirror_eventは削除。parser callbackからOS/URL/clipboard読出しやprocess起動を実行しない。既存clipboard native eventもこの有限libraryでは外部操作しない。

ColorRequestはTermの動的overrideがあればその値、なければhost base paletteを使う。色の入力はu8 RGB値の型で表し、HexColor::from_sourceのinvalid→black処理を削除する。未知indexを黒などへ読み替えない。

## Context / geometry / appearance
旧query.rsは削除し、恒久的context.rs/events.rsへ責務を分ける。QueryContextはPalette、Option<Appearance>、Option<CellPixels>。PaletteはANSI256色とforeground/background/cursorのRGB値、標準色cube/grayscaleを持つ。初期themeの既定は現在の製品配色で、任意文字列のfallbackではない。CellPixelsはprivate非zero u16のwidth/heightとfallible constructor、未提供はNone。

Event stateは現在Sessionのcols/rowsとcontextを保持し、resize時に同期する。pixel問い合わせ14t/16tは実CellPixelsがある場合だけ回答し、計算はu32で行う。char dimensionsは現在stateから回答できる。9x17固定値や不明な値の0化をしない。u16乗算へ戻す負対照で大寸法の退行を捕まえる。

996 queryはappearanceがSomeの場合だけ997で答える。2031購読はTerm自身が所有するboolで、DECRQM/RISもこの実stateを使う。Session::update_contextは実palette/appearanceの変更があり購読中ならOwnerだけへ通知する。同じ明暗でもpalette変更なら通知する。独立したnotify_appearance_may_have_changed API/Operationは削除する。未提供appearanceには応答しない。

## Typed metadata
Metadataはprivate immutable値とgetter。titleはArc<str>、progressはvalidated Progress（state0..4とOption percent0..100）、cwdはvalidated CwdHint。CwdHintはfile URIそのものを最大16KiBで保持しhostを落とさない。file以外・credentials/query/fragment/control/不正percent/BOM prefixを拒否する。local_pathへの変換は可能な時だけで、FSを開かない。

OSC7はstrict file URIとして受理。OSC9;9は通常ConEmu fieldの一対ASCII引用符だけを外し、現在OSのabsolute path・4096bytes/controlなしを検証してfile URIにする。JS trim/Windows字句模倣/CwdPlatformを削除、相対pathの推測なし。invalid updateは最後の正常hintを保持する。ProgressはOSC9;4の正常範囲のみ、hiddenは解除、state2/4のpercent省略をOptionで扱う。unknown OSCの実行系機能は導入しない。

RISはmetadata・title stack・購読・動的terminal状態をresetし、host contextを保持する。Session.resetは初期寸法/初期context/空metadataに戻す別batch。旧resetの例外再現は持たない。

## Facade / 所有 / 観測
ResponseRoleはOwner/Replicaを維持し、native responseを含む全生成はOwnerだけがqueueへ渡す。Replicaはmetadata/stateを解析してもresponse queue/overflowを消費しない。Sessionのinput/operation/cell admission、response64KiB/1024、projection8MiBの既存予算を維持する。

checkpointはprivate op journal、restoreは同じnative parserへ順序通り再生し、その都度再生応答を排出して保存時未取得分だけ戻す。Context/resize/partial-string/pending終端/roleを維持する。accepted operationが拒否やpoisonと混同されないよう事前検査とsticky poisonを維持。take_native_responses aliasを削除しtake_responsesだけを公開する。

Viewはnormal cell char/width/属性/linkを観測し、tab→spaceやlink→underlineの旧projection正規化とwrapped_from_previous APIを削除する。末尾WRAPLINEは通常wrapped getterで観測する。projection予算の試験は64KiB未満の有効linkを多数cellへ共有させ、8MiB超のownedコピーを拒否することを維持する。

## Consumer / 分割 / 検証
research A5の旧kernel/parser/query oracle専用試験を削除/置換し、session/response_role/native_widthの正常試験をcurrent APIへ直接変更する。新規native_parser/native_engine/native_metadata/query試験で正負・分割・CAN/SUB/ESC/overflow回復・実pixel/色/明暗・typed metadata・reset/checkpoint/role/Cell16bytesを検証する。旧expectedを変換するhelperなし。terminal_smokeはcurrent native機能を拡張し、engine_memory/probeのschema2は維持する。

- AC1: root全producer/consumer/feature/alias/old state API audit、allconsumer compile、旧依存なし。未使用包括artifactは次leafと明記。
- AC2: native parser/state/metadata/query/role/予算の正負、compactCell/Row安全、標準VT/UTF8、必要な局所負対照。旧oracle実行なし。
- AC3: compiler/host+terminal static/fmt、release端末/3scenario probe、既存14入口committed外部smoke、重要taskcheck/cross/fresh final/local task commit。正式製品/他OS/性能は親後続。

Parser→Term→events/context/metadata→Sessionという複数責務と所有を跨ぐため、次にarchitectureで経路/寿命/同時更新範囲を固める。不可分な型接続をT1、資料/productionはT2、外部test/review/deliverはT3へ分ける。新規恒久model追加と旧source包括削除を別leafにし、本workを数十file以内に抑える。
