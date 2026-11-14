# 仕様: finite端末query/metadata互換

## 概要 / 設計方針
既存VTEを唯一の制御列parserとして維持し、std専用opt-in constructorと借用hookで原典の情報落ちを補完する。外側に全VT filter/parserを新設する案は、状態機械二重化・中断や分割のずれ・保守とCPU負荷のため採らない。root researchの133case/path50、c071a1a baseline各100/133（metadataを除くactive projection）を入力とする。実PTY/無期限live/ANSI wireは対象外。

## 依拠する既存の事実
research F1–F17と末尾の追加実測に依拠する。具体的にはMirror.ts:119–160/275/291–382/404/427、InputHandler.ts:1667/2245/2653/2720/3416、parser Params.ts:7/72/133/213、VTE lib.rs:45/420/510/522/575とansi.rs:293–355、terminal lib.rs:137/178/253–301。sourceはsources.json/parser-sources.json、query/metadataの実値はoracle.json。URLのLinux8caseは研究probeで確認、Windows normalizeは以下の契約に従い実装する。

## 対象範囲
- owned VTE src/lib.rs/ansi.rsと新規xterm_params.rs（固定main32/sub32）、source hash/patch/notices。元Params型/既定constructorの意味を変えない。
- owned kernel event.rsとterm/mod.rs/cell.rs（query snapshot/listener/mode lifecycle）。必要な小さいquery専用型は新規term/query.rsへ分ける。
- terminal src/lib.rsと新規query.rs/metadata.rs（pathを含む）、view.rs必要箇所。tests/default traces/比較/限界/checkpoint、既存terminal_smoke。
- 新query-metadata oracle/採取/監査、known-differences、docs/親進捗。元47/92 fixtureは変更しない。

## parserインターフェース / データ構造
stdの`Processor::new_xterm()`（内側Parserも対応constructor）でcompat control状態を最初から有効化する。既定newは現状のまま。途中切替は提供しない。追加stateはopt-in時のみ生成し、u32 main32とi32 sub32（空sub=-1）、offsetとreject状態を固定長で持つ`XtermParams`へ蓄積する。数字は2^31-1へ飽和、main/sub各上限を超えた分だけ原典通り無視する。元u16 Paramsも既存経路のまま保持する。query hookはnativeのparameter overflow拒否より前にxtermの保持分を観測でき、構文不正なsequenceは処理しない。

Handlerにstd専用の借用callbackを追加する: `xterm_csi(&XtermParams, &[u8], char)->bool`、`xterm_osc(&[u8], success:bool, bell:bool)->bool`、`xterm_dcs_start(&XtermParams,&[u8],char)->bool`/`xterm_dcs_end(&[u8],success:bool)`、`xterm_esc(&[u8],u8)->bool`。既定はfalse/no-op。trueならその制御列を元dispatchへ二重に渡さない。OSCはopt-in時だけ既存raw bufferへdelimiterも保持し、native fallback用のfield indexを対応させる。raw hookは16fieldで切れる前の全bodyを借用する。CAN/SUBの失敗理由を渡し、default constructorでの元callback列は維持する。DCSはstartが選択したqueryだけ蓄積し、成功/中断を区別する。std opt-inではUTF8 DCS bodyの非ASCII byteを落としたり、continuationの0x9cをSTと誤認しない。

Sessionは入力のUTF8 C1制御codepointだけを対応する7bit表現へ正規化してから同じProcessorへ渡す。CSI/OSC/DCS/ST、IND/NEL/HTSを対応させ、その他原典が未登録executeとしてgroundへ戻すものはcancel相当へする。UTF8のcontinuation一般をC1と解釈しない。操作journalには元の文字列を保持し、input_bytesも元UTF8 byte数で数える。これは文字コード変換であり第二のVT parserではない。全分割はstrの境界で検証する。

## kernel/listener境界
属性compatとは別にmonotonic `enable_mirror_queries()`を持ち、SessionがTermとProcessor両方を初期化する。EventListenerにdefault no-opの同期借用`send_mirror_event(MirrorEvent<'_>)`を追加する。kernelはHost/URL/theme処理を持たず、CSI/OSC/DCS/reset/2031の情報とfixed `QuerySnapshot`（cursor+pending、dimensions、scroll margins、native mode、sourceのmouse protocol/encoding・cursorBlink option・protected/sync）を送る。参照を保持しない。

opt-in private/ANSI h/lはXtermParamsの保持分を使って既存Term Handler操作へ適用し、他modeを落とさない。2031はsubparams無しの値だけwrapper通知へ、2026は状態だけ更新しnative同期bufferへ遅延させない。mouse protocol/encodingのsource状態はfixed enumで保持し、setは排他、いずれの対応unsetでもNONEへする。private3は原典window option無効として無視する。cursorBlink optionはprivate12、convertEol optionはANSI20で変わりDECSTR/RISでも保持する（描画overrideとは別）。mouse状態は元source/CoreMouseに従い、reset差を実測testで確認する。

protectedはCell Flags u32の空きbitへ置き、CSI Ps " qの0/2解除・1設定をcursor templateへ適用する。SGR0/DECSTR/RISで解除し、save/restoreは既存templateのコピー規則に乗せる。今回selective eraseや保護cell全描画の完成を主張しない。sourceの残るANSI差は親T3へ残す。

## 公開API / 所有と保存
既存Session::new(Config)はdefault QueryContextで作る。追加`new_with_context(Config, QueryContext)`、`update_context(QueryContext)->Result`、`notify_appearance_may_have_changed()->Result`、`metadata()->Metadata`、`take_responses()->Vec<String>`を提供する。旧take_native_responsesはdeprecated aliasとして残し、新constructorからは今回検証した互換応答を返すことを明記する。native handlerの生応答を別queueからPTYへ流すAPIは作らない。

QueryContextはPalette/Appearance/CwdPlatformの固定値。Paletteはforeground/background/cursorとansi16のHexColor（入力は7ASCII byteの#RRGGBB、内部は#を除いた6桁を保持、不正入力は000000、case保持）。CwdPlatformはPosix/Windows、既定はtarget OS。metadataはprivate Arc<str>のtitleとoptional progress/cwd、読み取りgetterを持つimmutable snapshot。getter時に他の巨大fieldをコピーしない。

初期contextをSession/Checkpointに保持する。context変更はBox/Arcの小さいjournal variantにし既存Writeのenum幅を巨大Paletteで膨らませない。変更無しはno-op。通知が実際に状態/応答を変えるときだけopを記録し、operation admissionを先に行う。復元はcontext変更/通知も順に再生、各op後queueを排出しcheckpoint時の未取得応答だけを戻す。metadata/2031/lastAppearanceは再生で復元する。Session.resetは新しい有限batchとして元寸法/予算/初期context/空metadataへ戻る。入力RISはmetadataと現在context/optionを保持し2031だけ解除する。DECSTRは2031/metadata/contextを保持する。

## 振る舞いの詳細
- DA1/DA2/DSR/private CPR/DECRQM/DECRQSSはresearch F2–F5の原典値・first parameter規則・設定依存を返す。CPRのpending x=colsを失わない。?996があればappearance応答を先に出してから先頭Psのprivate CPRを処理する。未知DECRQSSはP0$r、mは固定0m、 qはoptions blockの2からcursorBlink option分を引く。原典無応答のESC Z/keyboard queries/18t等をnativeへ答えさせない。
- pixelは固定cell9×17/window dimensions、resize後の値。色queryは現在context、OSC10等はbody厳密?、OSC4はJS Number相当（trim/空/進数/exponent/符号/整数判定）でindex0..15。matched queryだけ順に返し、設定操作に対するnative応答やpaletteの混入を防ぐ。複数色も各responseがqueue上限へ個別に入る。
- titleはOSC0/2のbodyに原典sanitize、trim無し。OSC9;4はbody保持、9;9はpath helperが有効な場合だけcwd更新、OSC7は無効ならcwd=null。title stack22/23tは原典で無効なので消費し、nativeの大きいtitle clone増幅も防ぐ。
- 2031 enableは現appearanceを基準に通知無し、明暗notifyはenableかつ差がある場合だけ1件。queryも基準点を更新する。palette変更自体は通知しない。
- path helperは研究50case入力。OSC7はurl2.5.8のfile scheme/pathをstrict percent decode+UTF8検証し、Windows drive URLだけ字句normalize。OSC9はJS trim（FEFFを含み0085を含まない）→両端quote除去→sanitize→OS別絶対path検査。Windowsはdrive絶対/UNCだけ、区切りを\へ統一しdot/dotdotをroot/UNC shareより上へ出さず、trailing separatorとdrive caseを保つ。FS/UNCへのアクセスは行わない。

## エラー / 資源 / ドメイン
既存input/operations/cell/projectionとresponse64KiB/1024の共有上限を維持する。response overflowは部分処理+sticky Poisoned、reset以外の変更/checkpointを拒否。contextやnotifyもhealthy/admission後に変更し、拒否時はqueue/baselineも変えない。

raw control/metadataは有限input最大64MiBから派生する。原典OSC/DCS handlerのpayload10000000 UTF16 unit上限を越えた選択bodyは消費して処理しない。DCSは対象だけ保存し、超過後は中身を保持し続けない。constructor/defaultの固定bufferとnative row cache/Vec容量を論理予算から除外していることを文書化し、RSS上限や削減率とは呼ばない。metadata snapshotはArcで共有、field更新以外の文字列複製を避ける。checkpointを多数保持するcaller負担は従来通り明示する。

Entityは作らずUUID不要、Nodeはfixtureだけ、拡張Node据置/音声Python/Vue維持の方針に変更無し。原典/live/state不変更、source照合はrootのみ。新規独自実装はVTE固定param、kernel query境界、facade query/pathの小さいmoduleに分け、数十fileを超える独自実装へ膨らむなら再分割する。

## 検証 / 受け入れ基準との対応
- AC1: frozen hash/宣言無改変採取、元92case不変、133case/path50の全byte再生成。
- AC2: 元92と追加queryを含む133case×2profileでactive projection/応答/metadataの宣言範囲を比較、旧query5残差を解消し未達を新known差へ押し込まない。
- AC3: 一括/文字分割/部分CSI・OSC・DCS/checkpoint、context・notify再生、両buffer/history、reset/resize、pending responsesの重複無し。
- AC4: title/progress/cwd/50path/invalid/sanitize/reset/通知の型つきAPIとfixture比較。
- AC5: default trace/Term default/owned hash/patch/license、u32/semicolon/abort/C1/native応答抑止、admission/Poisoned/Arc metadata/selected payloadの境界を検証。
- AC6: 重要taskcheck/cross/全workspace checks/外部detached worktree13smoke（既存--terminal拡張）/独立最終review・修正再review、taskごとlocal commit。親T3は未完了で次live/ANSI/PTYへ継続。
