# 調査: 端末query/metadata

## 調査の問い
Q1: 応答の唯一の所有者・先取り順・未応答は何か。Q2: palette/appearance/pixelsとresetの状態は何か。Q3: title/progress/cwdとpathの正確な規則。Q4: VTE境界はどこまで使え、追加保存/資源をどう制御するか。Q5: どの固定入力で差が検出されるか。

## 判明した事実
- F1: 原典HEAD176b20258b2082fa92b70abebc07e08e3023caef、tracked clean。rootがMirror/test/TerminalHost/cellPixels/theme/TUI/QueryFilterを直読、sources.jsonにhash。Mirror.onResponse→PTY.writeはTerminalHost.ts:178。TUIは応答を送らず、WebはQueryFilter.tsで握りつぶす。今回の有限libraryをそのままlive/PTYへ接続しない。
- F2: Mirror.ts:119–160/291–382。DA/DSR/DECRQM/DECRQSSはheadless内蔵、OSC4/10/11/12・?996n・2031・14t/16tはwrapper。?996/2031はgroup全体を調べ常にfalseで内蔵へ委譲するためappearance応答が先に出てから先頭PsのCPRが続く。pixelは先頭Psだけ見て14/16を消費する。他tを一律応答しない。ESC Zは今回の原典で無応答（query-da-parameters実測）。
- F3: query-cpr-pendingはcols8でCPR1;9を返す。origin中のCPRもviewport絶対位置（query-cpr-origin）。DA1は?1;2c、DA2は>0;276;0c。InputHandler.ts:1667/1703/2653/2670（前work reference、同bundle hashをroot照合）。
- F4: requestModeは先頭Psのみ。ANSI2→4/12→3、未知0、その他は状態に依存。private3はwindow option無効で0、8→3、67/1005/1015→4、1048→1、2031はwrapper登録されていても0。mouse protocol/encodingは相互排他で、別protocol/encodingをunsetしてもNONEへ戻る。InputHandler.ts:2245、query-modes-*/query-mouse-transitions。
- F5: DECRQSS mは実SGRにかかわらず0m、"pは61;1、"qはprotected状態、rはscroll margins、 qはoptions cursorStyle/cursorBlink、未知bodyはP0$r。CSI5 SP qの描画overrideと問い合わせのoptionsは同一ではない。query-dcs-status/state/protection-resetで実測。InputHandler.ts:3416。
- F6: 同一palette OSC4内は最初のqueryでpaletteを1回取得。indexはJS Number+Integer、0..15のみ。空文字/0x1/1e1/+2/-0も通る。OSC10等はbody厳密?だけ、設定を挟んでも次queryは現在のpalette設定値。hexは#RRGGBBのみ有効、文字caseを保って各pairを複製、不正は0000。Mirror.ts:313–352、query-color-*/query-palette-update。
- F7: pixel cellは固定9×17、windowは内部cols×9/rows×17。resize後に更新。cellPixels.ts:9/18、Mirror.test.ts:561。
- F8: 2031enableは現在appearanceを基準点にするだけで応答しない。変更通知は有効かつ前回値との差がある時だけ。?996queryも基準点を更新する。RISはenableだけ解除、DECSTRはwrapperのenableを解除しない。Mirror.ts:155/275/357、query-appearance-*。
- F9: titleはOSC0/2の原典イベントをsanitizeして保持、前後空白をtrimしない。OSC9;4;はbodyを検証せず文字列のままprogressへ。RISでtitle/progress/cwdを消さない。無効OSC7はcwdをnullへ、無効OSC9;9は以前のcwdを保持。CSI22/23tのtitle stackは原典windowOptionsで無効、titleを変えない。metadata-*実測、Mirror.ts:119/258/320/404/427。
- F10: sanitizeは0..8/11/12/14..31/127だけ削除。OSC parser自体はTAB等も無視し、CAN/SUBは中断してhandlerを呼ばない。helper単体のOSC9 pathではtrim後引用符除去→sanitize→サーバOSの絶対path検査→Windowsのみwin32.normalize。trimはJS仕様なのでU+FEFFとU+0085をRust whitespaceへ同一視できない。原典path34を保持し追加16を含む50caseを採取した。
- F11: OSC7はWHATWG URL→file scheme→decodeURIComponent(pathname)、Windowsでdrive付きpathnameのときだけwin32.normalize。url2.5.8+strict percent/UTF8 decodeの研究probeはLinux8case一致。Windows lex normalizeは未実装。url版/MSRV1.63/MIT OR Apache-2.0は実cached manifestで確認。公式APIも[固定版資料](https://docs.rs/url/2.5.8/url/struct.Url.html#method.parse)で確認。URLは解析だけでnetwork/FSへアクセス不要。urlはidna compiled_data等を含むので採用時は追加依存をlock/性能台帳で把握する。
- F12: 現VTEはCSI u16飽和65535/32個main+sub共用、OSC16fieldでdelimiter自体を保存しない。原典はmain32/sub32別、2^31-1飽和、OSCbodyはsemicolonを保持してその先も処理する。raw original frameが無ければquery-large-number/color-many-pairs/metadata-many-semicolonsを後段で修復できない。vte/lib.rs:45/510/522/575、params.rs:5/19、reference/Params.ts:7/72/133/213。
- F13: 元VTEはCAN/SUBでOSC dispatchを呼び、DCSには既定の有意味処理が無くunhookの成功理由もHandlerへ出さない。原典はCAN/SUBでOSC/DCSをabort。utf8 C1 CSI/OSC/DCS/STも原典で機能するがVTEは7bitのみ（lib.rs冒頭）。query-c1-controls/osc-cancel/dcs-cancel/unicode-body。query scopeで処理境界の補完が必要。
- F14: VTE Processorは2026同期updateを2MiB native bufferへ貯める経路を持ち、原典はquery中も2026状態を応答する。現Sessionではquery-sync-modeのSET応答がRESETになった。ansi.rs:293–355、query-sync-mode。query-mode overflowは32以降を原典が無視する一方VTEがsequence全体を無視し、query-2031-past-32でinputModesまで差が出た。
- F15: native title stackは最大4096個のString clone（term/mod.rs:2405）。大きいtitleを繰り返しpushすると有限入力でも増幅する。原典はtitle push/popが無効なので、今回これをnativeへ渡さずに契約と資源を揃える必要がある。巨大な実割当は行っていない。
- F16: c071a1a製品を研究probeで133case×2幅profile比較しactive projectionは各100一致/33残差。title/progress/cwdは未公開なのでbaselineでは比較していない（100という数をmetadata合格と扱わない）。baseline.json/build、probe/src/bin/baseline.rs。原典92case object不変をroot確認。
- F17: 現finite Sessionはinput4MiB/max64MiB/operations65536/max1M、response64KiB/1024 sticky Poisoned、owned projection8MiB。checkpointはop replay後操作ごとresponseを排出し未取得分だけ戻す。query context変更/通知も再生順を持つ必要がある。crates/terminal/src/lib.rs:137/178/253–301、view.rs:226。

## 影響範囲
owned VTEのraw control/param/termination/default dispatch、kernelのquery state/mode/read-only snapshotとlistener境界、finite facadeのcontext/metadata/response/checkpoint、採取/固定比較/smoke/docs。既存parserを捨てて全VTを新規実装する必要は無いが、u16/OSC delimiterの情報落ちをlistener側だけで修正することはできない。

## 実現性 / リスク
原典のquery/metadataは同期で処理できる。文字列/配色/contextの所有とcallbackの副作用を明確にする。C1/OSC abort/u32 params/同期modeの順序が主リスク。default parser/kernelの挙動を保つopt-inと一括/文字分割/checkpoint/default trace/負対照を組み合わせる。全ANSI/保護cellの描画/実PTYまでの成立を意味しない。性能は正式未測定。

## 実装アンカー
- A1: third_party/vte/src/lib.rs Parser/advance_osc_string/action_osc_put_param/action_csi_dispatch/action_paramnext/advance_dcs_passthrough、src/params.rs、ansi.rs Processor/Performer/Handler。raw data/termination/params/default境界。
- A2: third_party/alacritty_terminal/src/term/mod.rs Handler impl/identify_terminal/device_status/report_mode/report_private_mode/set_private_mode/unset_private_mode/reset_state/xterm_soft_reset/push_title、src/event.rs EventListener。readonly cursor/margins/modeと同期query境界。
- A3: crates/terminal/src/lib.rs EventSink/Responses/Operation/Session.write/checkpoint/restore/reset、view.rs。既存有限admission/response/checkpoint。
- A4: crates/terminal/tests/{compat,session,parser_defaults,kernel_compat}.rs、examples/terminal_smoke.rs、tools/compat/terminal、docs/terminal-core.md。研究oracle132/path50と原典92不変を入力に比較する。
- A5: URL/strict percent decodeはprobe/src/main.rs。Windows絶対pathの字句正規化は未特定（designで範囲を決め、coding時に実装対象を特定する）。

## 実装時の注意
default Handler traceを保持、query outputをnativeと二重に出さない。groupの2031/996で他mode/CPRを落とさない。原典title/progress/cwdのRIS保持、DECSTRで2031保持を忘れない。metadata/key入力をPTYで実行しない。原典への書込/稼働paneの操作禁止、rootだけがsourceを照合する。

## designへの申し送り
最低限のopt-in raw control/独立u32 param/成功理由を既存parser上に追加する案と、外側filter parser案を比較する。二重の状態機械/全VT再実装・per-cell mapの保守負荷を避けたい。contextは固定値を保持し、設定変更/通知をop journalへ残す。metadataのimmutable cheap snapshotにArc<str>等を使えば他fieldの巨大copyを避けられる。返答queueの共有64KiB/1024/Poisonedを維持する。query5残差を解消し133case/path50で比較、新入口を増やさず--terminal smoke拡張。parentT3は未完了のまま次live/ANSI/PTYへ継続。

追加実測: query-option-lifecycleでCSI?12hのoptions cursorBlinkはDECSTR/RIS後も保持され、DECRQM12はSET、DECRQSS qは1 qとなった。描画overrideのresetとoptionsのresetを混同しない。

追加実測: query-mouse-transitionsを同じcase内で延長し、DECSTR後もCoreMouse protocol/encodingは保持、RIS後はNONEへ戻ることを確認。opcode fixtureは133件のまま、sourcesのoracle hashを更新した。

T3補足: ANSI20のoptions convertEolはreset後も保持される（InputHandler.setMode:1750とquery-option-lifecycleを拡張して確認）。native Mode20 flagのRIS保持とC0 LF/VT/FFのCRをquery modeだけで補完する。T1 baselineは元入力oracle-at-t1.json/Git f20e12fの100/133であり、後から拡張した同名option caseと同一入力だとは扱わない。
