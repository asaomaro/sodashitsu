# 仕様: native Vue画面からの日常端末操作

## 概要
Rust serverがVueの固定compiled assetsを配信し、current Cookie/HTTP/WSで認証/workspace/実PTYを操作する。xterm6はnative確定cellの表示/選択/IME/input widgetとして利用し、app VTをserver以外へ解析させない。backendの旧Node adapterは作らない。

## 設計方針
research F1〜F10とD2/D3に従う。単一current typed契約、tokenは送信後に消しURL/storage/log禁止。clientはconnection epoch/run/transaction baseを検証して画面適用後だけACK。no input replay。原本UUID/configの通常restartと旧版移行を混同しない。

## 対象範囲
web/の独立Vue package・strict typed client/model・native row display/input・基本components/styles・unit/E2E・追跡dist/license、Rust terminal current palette/limits、server WS input/static assets、current smoke/docs。product fileはcompiled assets/license/test込み40〜45程度以内のsliceを目安にし、画像/フォーム/レイアウト/全設定/agent等は親後続へ残す。

## 依拠する既存の事実
research F1〜F10/A1〜A7に一次確認の出所を列挙。current Rust contractはcrates/server/src/runtime/{ws,http,panes/hub}.rs、terminal/src/{render,context,lib}.rs。published xterm provider/write/selection/textarea APIは固定6.0.0のtypingsとsource、実現性はresearch/display_probe.cjs。UI規範はresearch記載のW3C APG/HTML dialogと固定LoginView/TerminalPane。frontend package自体は存在しないため新規に作る。

## インターフェース / データ構造
### Rustとwire
- RenderSnapshot/terminal_beginへhost_palette（foreground/background/cursor/ansi256 RGB）とlimits（max_columns/max_rows/visible_cells/allocated_cells/scrollback）を追加。現SessionのQueryContext/Configからコピーする。既存override paletteは分離する。same_displayはこの現在値も比較する。
- WS pane_input request(id,params:{pane_id,run_id,data_base64})。base64url no paddingのcanonical bytes、raw1〜8192。socketのcurrent ConnectionGrantを使い既存Operation::Input→ownerへ渡す。最大message/frame16KiB、pane_input以外はUTF8 byte1KiBを維持。入力240/s/通常query20/s、既存queue32/child入力予算を維持。接続/run不一致/満杯を明示拒否する。受理後の待機期限はoutcome_unknownであり未受理と偽装しない。
- HTTP操作とstatus/current stateも使用し、既存認証/Host-Origin/TLS/失効/accepted保存を維持。WS inputのreplyは既存id/result/error形を直接使う。
- GET /と固定asset whitelistだけをRustから配信。bundleはweb/dist/index.html,assets/app.js,assets/app.cssとlogo/font/必要license、asset pathは静的に列挙し任意FS/path traversal readerなし。CSP script/connectは同一origin、object/base/frame拒否、xtermの動的styleだけ許可。現在のno-store/security headerとboundsを守る。frontend build済distを追跡しcargo buildだけでもUIが入る。build/testのNodeは製品serverで起動しない。

### Browser client
- Stateはauth_required/connecting/ready/reconnecting/protocol_error、connection epoch・CID・current document/status/runを所有。WS request IDsはu32でpending最大32、5秒で結果不明、送信後の操作を自動再送しない。input queueは64KiB/32jobs、raw chunk8KiB、旧epoch/runのqueueを破棄して理由を示す。onBinaryはraw byte、onData/IMEはUTF8。
- JSONはcurrent strict fields/types/ranges/UUIDを検証する。frame byte/transaction16MiB、sequence decimal u64、base・pane/run・row references、column layout/UTF8境界/style spansを確認。begin/rowsは非表示pending、commitで現辞書を参照行だけに切替える。old snapshotのcell objectはcloneせず共有参照する。malformed/stale/欠落はACKせずcloseしてprotocol error、手動再接続導線。
- selected workspace/paneはlocal view。初回はsaved focusまたは最初、他clientのfocusで切替えない。削除された選択対象は残り先頭か空画面へ移る。statusからrun取得、exited/not_running/failedと起動/停止の可否を表示する。
- network closeはsession照会→401ならlogin、validなら有界backoff再接続。6失敗後は手動再接続。new CID/runを取り直しsnapshotから再開する。旧inputは再送しない。selected1paneだけを購読し、選択変更で解除/rendererを破棄する（複雑なmulti-pane配置は後続）。

## 振る舞いの詳細
### 端末表示と入力
xterm public write callback後にACK。providerはnative cellの幅/combiningから作り、serverへwidth profileを返さない。全体snapshotはnormal history/visible→alternateの確定cellとstyles/metadata/input modesを表示する。通常更新は変化行とscrollを差分でpaintし、全履歴resetを毎tickしない。geometry/reflow/再接続など再構成時はviewport/最下部状態を保存して全snapshotを適用する。表示用制御にはnative glyphとURLを安全に符号化し、Tabのpaintと原文copyを区別、hyperlinkは明示clickのhttp/httpsだけ。metadataはtextContentで表示する。

通常キー/テキストIME/paste/選択copyはwidgetを使い、native application cursor/keypad/paste/focus/mouseのmodeを反映する。kitty5flagsはブラウザが受け取るkeydown/up/repeatと確定textから標準encoderで送る。composition途中は送らず、確定textは1度だけ。OS予約キーなどbrowserが受信しない入力は生成しない。Ctrl+Shift+Mで端末からUIへfocusを戻す専用shortcutを表示し、IME中には奪わない。dialog/別input/非ready/古いrunからPTYへキーを流さない。resizeは実DOMのcell/grid pixelを使い、current limitsの範囲に収める。受信geometryだけを契機に別clientのサイズを奪い返さない。window focus/実container resize/明示fitで送る。

### UI操作
- loginはlabel/password/form submit、busyと401/403/429/network理由を示す。ログイン済Cookieはsession照会で復帰し、logout/失効後はloginへfocus。
- 新規workspaceはbutton→native dialog、cwd絶対パスとprogram（Linux初期値/bin/sh）を入力し作成。Escape/取消で未送信値を破棄し起点へfocus。accepted処理中は取消と偽らず閉じるだけにし、root側で結果を観測して一覧/結果を更新する。
- sidebarのworkspaceは通常button list、Tab/Enterで選択→端末focus。狭幅では同じ状態をnative selectへ表示してtoolbarは折り返す。
- 削除/停止は確認dialog、初期focusは取消。確定後だけcurrent操作へ送り、不明/失敗を成功表示しない。削除後は残りの選択か新規buttonへfocus。startは明示操作で現在status/runを再照会。
- 他componentのUIをダミーで置かず、未結線のサービス画面は後続feature workで追加する。

## ドメイン固有の考慮
native UUID/run/connectionを区別しshortIdは表示だけ。token等をURL/storage/logへ出さない。色・glyph/hyperlink/cwdは表示hintで権限ではない。accepted child/保存/停止はcallerが閉じてもownerを失わない。原本/frozen/稼働環境は不変更、試験はprivate temp/port/browserのみ。

## エラー処理 / 異常系
401は再認証、403は接続元拒否、409はrun再取得し旧input破棄、429は未受理として通知し再送しない、outcome_unknown/network切断は結果不明として出力/一覧の確認を促し再送しない。malformed frameは入力を止め明示error。観測限界/ACK期限1013は新snapshotへ戻る。resize上限はcurrent limitsで抑え、accepted失敗は表示する。起動/保存/終了不明を成功にしない。

## 受け入れ基準との対応
- AC1: 隔離release server/current tokenで実browserからURL/login/Cookie復帰/logout/失効、compiled assetsとCSPを確認。
- AC2: browser操作でowned temp cwd/programの作成/選択/取消/削除/停止/start、実保存UUID/通常restart後statusを照合。
- AC3: root手製PTY fixtureのUnicode/SGR/履歴/alt/modes/実input記録とbrowser DOM/screenshot/送受信framesを観測。IME/paste/copy/resize/ACKと表示幅を確認する。test自身のWSをbrowser反映の合図にしない。
- AC4: browserの接続遮断/再接続、別tab・失効/不正frame/容量/child error/exitを操作し、CID/run/入力不再送と可視状態を確認。
- AC5: 手製unit/scoped/browser E2E/static/release/committed外部smoke/独立review/local task commits/docsを記録、画像等の後続scopeを親台帳に残す。
- AC-I1: 実browserでform Enter/button→dialog open、Escape/取消/閉じるのserver要求とfocusを観測する。
- AC-I2: browserの作成/削除/停止/startの確定・取消を実Rust状態と照合、非ready送信不可をUI/framesで確認。
- AC-I3: keyboardだけでlogin/作成/取消/一覧選択/端末→UI shortcut/scroll/copy/pasteの導線を実browserで通す。
- AC-I4: browser activeElementを観測しopen時入力/安全な取消、close起点、選択後terminal、削除後の残り/新規へ戻ることを確認。
- AC-I5: browserのfocus/composition/shortcutイベントと実PTY側受信を照合し二重/漏れを検出、狭幅viewportでも全操作が見えることを確認。
