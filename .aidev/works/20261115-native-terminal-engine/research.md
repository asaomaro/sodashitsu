# 調査: native terminal engine（調査中）

## root確認済み一次資料
- [XTerm Control Sequences](https://invisible-island.net/xterm/ctlseqs/ctlseqs.html)、DECRQM/DECRPM、DSR/CPR、SGR/DECRQSS、OSC。UTF8をdecodeしたUnicode C1を制御列としてもう一度処理しない説明も確認。旧facade advance_inputのUnicode C1→7bit再解釈は外す。残る細部はdesign前に該当節をroot再読する。
- [Contour dark/light detection specification](https://raw.githubusercontent.com/contour-terminal/contour/master/docs/vt-extensions/color-palette-update-notifications.md)を全文root確認。996問い合わせ/997応答と2031購読は通常の拡張機能として維持し、Node再現ではなく現在contextに基づく通知にする。購読時と通知時の寿命/resetは現行仕様としてdesignに明記する。
- [Windows Terminal progress](https://learn.microsoft.com/en-us/windows/terminal/tutorials/progress-bar-sequences)をroot確認。OSC9;4はstate0..4、progress0..100。任意のbody文字列保存をtyped値へ変更する。
- [iTerm2 escape codes](https://iterm2.com/documentation-escape-codes.html)と[RFC8089](https://datatracker.ietf.org/doc/html/rfc8089)は開いて概観済み。OSC7/current directoryの該当原文・path/URI境界はdesign前にroot追加確認が必要。Kitty color-stackページは996/2031の根拠ではなかったため採用しない。検索結果の第三者まとめも根拠に使わない。

## root source確認済みアンカー
- A1: third_party/vte/src/{lib,ansi,xterm_params}.rs。new_xterm/optional XtermParams/u32main32/sub32/borrowed raw OSC/DCS callbackとUTF16上限、旧hooksを削除し、registryの同version0.15.0 native parser/dispatchを出発点とする。通常std OSC Vecは無限追加なのでnative側にも有限byte capとoverflow/cancel後回復を設計する。old10M UTF16 capを名前だけ変えて残さない。
- A2: third_party/alacritty_terminal/src/term/mod.rs。compatibility_extensions/mirror_queriesと約24箇所のstate分岐、term/query.rs、EventListener::send_mirror_eventを除去。registryの同version0.26.0 native Termとfield/flagsアクセスを比較。compact Cellのgetter/setter/clone共有への機械的な変更は必要。blink/overlineは正常属性として維持する。grid rowのxterm_wrapped_from_previousとEXPLICIT_SPACE/protected query再現も精査して整理。
- A3: native Event::{PtyWrite,Title,ResetTitle,ColorRequest,TextAreaSizeRequest}とWindowSizeをroot直読。現在facadeはPtyWriteだけ扱い他はMirrorへ委譲。native event/contextへ直接接続する。上流text_area_size_pixelsのu16乗算は大寸法でoverflowし得るので、実pixel応答導入時はu32以上で計算する必要がある。架空pixel9x17を返さない。
- A4: crates/terminal/src/{lib,query,metadata,view}.rs。QueryContext/Palette/HexColor/CwdPlatform、js_trim・Windows字句helper・invalidfallback・raw進捗/alias、非reflow resizeとC1再処理/行wrap診断、Operation journal/context/notifyとcheckpoint/role/budget。typed current構造へ変更し全consumer直接更新、旧型bridgeなし。response queue64KiB/1024、projection8MiB、Cell16byteとrare ownershipは保持。
- A5: terminal/tests/{kernel_compat,kernel_queries,parser_controls,parser_defaults,queries,session,response_role,native_width}.rsとexamples terminal_smoke/engine_memory、performance probe。旧oracle専用を削除しnormal parser/state/query/metadata/安全予算を手製nativeで検証。全public producer/consumer/testもcompile対象、既存fixture由来expectedを現行schemaへ変換するhelperは作らない。
- A6: compact Cell/storageとGridCell flagsは16byte保持のためowned accessor API。通常upstreamstateを戻す際にfg/bg/flags/extraの機械的なアクセス差を適用し、COW/clone/drop/pointer provenanceは触らない。std Color/Flag全値を保持する検証は残す。旧330case oracleとsource hash-patch/包括toolsは独立cleanupへ。

## 次の調査
VT問い合わせの該当一次節・OSC7原文・upstream native API/handlerの不足分、borrowedイベントではなくtyped owned通知の形、parser文字列byte/metadata/error/geometry/resetの具体的な予算と全consumer範囲を固める。未確認事項を承認済みとして扱わない。researchはまだ承認しない。

## 追加root照合（research継続）
- iTerm2一次文書のRemoteHost/CurrentDir節を直読し、OSC7はhostnameとpathを持つfile URLの通知であることを確認。RFC8089のfile URIを用い、CwdPlatform切替/Windows字句再現を残さず、URIを有界typed hintとして保持する方針を検討。hintはFSを開く権限ではない。OSC9;9の生path通知は通常の別protocolとしてnative OSのabsolute pathだけを検証し、old-format fallbackにはしない。
- XTerm一次文書のDCS $ q（DECRQSS）とDECRQM/DSR/DA節をroot直読。SGR/scroll-region/cursor-style等は現在stateから返し、unknown status requestを成功にしない。原文の応答の細部は実装直前にも確認する。
- pinned native VTE parse_numberはOption<u8>でOSC4のcolor indexが256以上にならないことを確認。不用意にこの境界を広げない。native Term::dynamic_color_sequenceはFormatter付きColorRequestを発行する。current colors overrideとbase paletteを正しく選ぶ必要がある。
- native TermのTextAreaSizeRequest formatterはnum_lines*cell_height/num_cols*cell_widthをu16で計算しておりoverflowする可能性。新しい実metric連携ではu32算術へ修正する（新規回帰試験/必要なfix-only負対照を検討）。cell pixel問い合わせ（CSI16t）はnative API不足分をtyped event/handlerとして設計する。
- native parserのstd OSC Vecとnative title stack（最大4096のString複製）も確認。finite入力capだけでは短いpush命令による複製量が大きくなるため、現行native予算としてOSC64KiB、title4KiB/stack32程度を設計で確定する。旧10M UTF16上限は撤去する。
- DCSのnative hook/put/unhookは標準handler側で未実装。DECRQSSを保持するには小さい有界ASCII requestの通常処理が必要。旧XtermParams/raw DCS adapterを移すだけにはしない。ESC/ST途中・CAN/SUB・overflowの完了/取消をnative parser側で区別し、途中のOSC/DCSをmetadata/応答としてcommitしない設計を確認する。
- native Session::resizeは既存非reflow wrapperへ結びつくが、xterm cursor clipping再現は不要。nativeの通常reflowへ戻すか現行明示policyをdesignで決め、checkpoint/両buffer/historyの正負試験を通す。wrapped_from_previousはxterm独立Row状態なので削除し、通常のWRAPLINE観測を残す。

本researchは未承認。次にパーサーの実際の状態遷移、typed context/metadata/API・全consumerと厳密な上限を確定し、design→architecture→tasksの独立点検を経て実装する。

## 調査の確定 / 実装アンカー追加
- A7: pinned VTEのchange_state/advance_dcs_passthrough/advance_osc_string/osc_endをroot直読。nativeはESCでstring callbackを早期dispatchし、CAN/SUBでもOSCをdispatchする。現行のtyped metadata/DECRQSS導入では、terminatorが完成するまでcommitせず、CAN/SUB/不正ESCなら取消す有限pending stateが必要。generic標準parserへ実装し、oldxterm raw hookを流用しない。std OSC64KiB/非std既定容量、OSC16fields超過はmessage全体を破棄、DCS status key16ASCIIbytes。overflowは終端まで捨てて回復する。上限/部分入力をnative試験にする。
- A8: upstream ANSI ProcessorState/Performer::hook/put/unhookをroot確認。DECRQSS body状態はProcessorStateに置けば複数advanceに跨って所有できる。typed Handlerで完了したstatus keyだけTermへ渡し、取消と不正bodyで成功応答しない。ABI変更を避ける目的の旧native/xterm二重経路は残さない。元source hashはresearch-upstream.json。
- A9: [ConEmu一次仕様](https://conemu.github.io/en/AnsiEscapeCodes.html)OSC9;9のcwdと9;4 progressをroot直読。cwdの一対ASCII引用符は当該protocolのdelimiterとして扱い、JS空白trimやWindows字句模倣は使わない。state2/4のpercent省略は通常のprotocolとしてtyped Optionで表す。Microsoftの0..100範囲と合わせて現行strict parserを設計する。ConEmuの他OSC（process実行等）は扱わない。

## 設計で採る現行policy（自主判断）
- native UTF8/Params・通常reflow/WRAPLINEを使い、xterm独立row state/space正規化/linkの論理underline/JS C1再解釈を除去。標準blink/overlineとmode45 reverse-wrapはnative状態の通常機能として残す。
- native Eventを用い、ColorRequestは実override/base palette、pixelはoptional実cell metricだけ、u32計算。appearanceはhostが明示した場合だけ。旧HexColor invalid→blackや架空pixelを持たない。
- title4KiB/stack32、cwd URI16KiB/rawpath4KiB、typed Progress。invalid値は直前の正常hintを変更せず、RISはmetadata/購読と動的状態をresetしhost contextは保持する。Session.resetは初期contextへ戻す別batch。
- current metadata CwdはURI自体を保持しhostnameを落とさない。native local_pathへ変換できないremote URIでもhintとして保持するがFSを開かない。file以外/credentials/query/fragment/不正percent/control/超過を拒否。native rawpathはabsoluteのみ、相対をcwd推測で直さない。
- oldtools/fixture/台帳/旧hashpatchの包括削除は次leafとし、ここで使わない。normal state/query/parser/metadataの新経路は全producer/consumer同時更新する。

root一次資料/actual source照合を完了。後続design/architectureで具体型・寿命・予算・ACと全対象を定義し、実装はその独立点検後。

## 実装直前の追加一次照合
[DEC VT510 DECSTR](https://vt100.net/docs/vt510-rm/DECSTR.html)はweb取得がXHTMLで拒否されたためrootがcurlで原文を取得し本文を直読（/tmp/soda-native-decstr.xhtml）。SGR/charset/insert/origin/keypad/cursor/margins/saved cursor等のsoft resetを記載し、DECAWMはreset後off。新規native soft resetはこのcurrent subsetを採用し、表示内容/現在cursor座標/host context/metadata/2031購読は保持、RISと区別する。旧NodeのDECSTRを再現する条件分岐を使わない。XTerm一次文書のDEC private CPRはdefault pageを前提にrow/columnの2値で回答すると確認した。
