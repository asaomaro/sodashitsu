# 調査: native Vue画面からの日常端末操作

## 調査の問い
- Q1: Vue/xtermの既存UI資産とcurrent native描画をどう結線できるか。
- Q2: ログイン/dialog/workspace/端末のキー・focusの規範は何か。
- Q3: current APIに不足する情報/入力経路、配信/build/browser検証の起点はどこか。

## 判明した事実
- F1: Rust版にはfrontend/package.jsonがない。root rg --files/package現物を確認。固定参照のwebはVue3.5.43/xterm6.0.0/Vite8.3.0/plugin-vue6.0.9/vue-tsc3.3.11/TS5.9.3、E2E Playwright1.63.0が実際にインストール済み。根拠 frozen packages/web/package.jsonと各node_modules/*/package.json実体、packages/e2e/package.json。root環境Node26.13.1/pnpm12.10.1、Chromium cache1243等あり。これらは既存環境の事実でlatest推測ではない。
- F2: 既存TerminalRegistryはraw app VTとANSI snapshotをxtermへ渡し、Unicode11 addon/query filter/コピー/マウス/画像/ファイル転送を別部品で持つ。新Rust WSはsemantic rowsでありこの通信層はそのまま使えない。根拠 frozen packages/web/src/term/TerminalRegistry.ts onOutput/onSnapshot、components/TerminalPane.vue、term/useTerminalSurface.ts、crates/server/src/runtime/ws.rs。旧consumerをbackend adapterで救済しない。
- F3: xterm6の公開Unicode providerはwcwidth/charPropertiesとwrite callbackを持ち、native由来の幅/結合文字と表示用SGRで確定cellを描ける。rootのheadless6実測はresearch/display_probe.cjsとdisplay-probe.txt。CJK/emoji幅2・spacer0・結合文字・SGR属性を確認。根拠 pinned typings/xterm.d.ts IUnicodeVersionProvider/Terminal.write と src/common/services/UnicodeService.ts、input/UnicodeV6.ts。これはUI側のcurrent描画、serverへ旧幅profileを追加しない。
- F4: xterm6 CoreBrowserTerminal.resetはselection/decorationをresetするがCompositionHelperはopen時に作られ、通常writeはcompositionを保持する。毎transactionのfull resetは選択/scrollbackを妨げるため差分が必要。根拠 pinned src/browser/CoreBrowserTerminal.ts reset/_setup/open、browser/input/CompositionHelper.ts。
- F5: native cellは標準Unicodeでcontrolを除外し、Tabだけ特別なcellとして残る。根拠 third_party/alacritty_terminal/src/term/mod.rs Handler::input/put_tab、terminal/tests/native_engine.rs UTF8 C1試験。UIの表示制御へglyph/URLをそのまま連結して命令にしない。Tabの表示と元text copyを区別する必要がある。hyperlinkはmetadata hintで実行許可ではない（CellRef.hyperlink）。
- F6: RenderSnapshotは両buffer/history/opaque row key、native幅layout/style/modes/override palette/metadataを公開する。host base paletteとnative寸法/cell admission limitsは現snapshotに含まれない。根拠 crates/terminal/src/render.rs RenderSnapshot/RenderCache、context.rs QueryContext/Palette、lib.rs Config::size。frontendでquery色や最大寸法を独立に決めるとdriftする。current native palette/limitsをproducerから直接出す必要がある。
- F7: WSは1KiB入力/通常query20毎秒、paneごと1未ACKと3秒、HTTP input8KiBは接続を閉じるREST。根拠 crates/server/src/runtime/http.rs websocket/admit、ws.rs Request/run、transport.rs。毎keyで新HTTP/TLS接続を作らない通常のWS入力経路をUIと同時に追加するのがdesign案。現在はWS入力methodなし。既存ConnectionGrant/Hub/ownerの同session/run fenceを再利用可能。
- F8: pane statusはtextから独立し、UUID/run/status/exitを有界に取得できる。保存済み通常restartはnot_running。domainにはworkspace.label/cwd/tabs/layout/panes/shellがある。根拠 crates/domain/src/model.rs、runtime/panes/hub.rs Slot::info、http.rs pane_status。UIの選択自体はlocal view state、別clientのfocusに自動追従すると操作中のpaneを取り替えるため分離が必要。
- F9: native kitty keyboard mode5flagsは有効だが、固定xterm6のsrcにはkitty mode state/encoderがなくCoreBrowserTerminal._keyDownは従来evaluateKeyboardEventを使う（rootがsrc全体と実装を直読）。current公式kitty文書は新しいxterm実装も一覧に挙げるが、その主張をこの固定版の能力と同一視しない。browserが受け取れるkey/IME textをcurrent native modeに応じて送るencoderが必要。根拠 [kitty keyboard protocol](https://sw.kovidgoyal.net/kitty/keyboard-protocol/) のkey/modifier/event/text/flags節と固定xterm source。
- F10: keyboard/IME/pasteはwidget外focusやdisconnect中に送らない必要がある。既存surfaceは選択paneのtextareaだけをTab停止点にする。根拠 frozen term/useTerminalSurface.ts syncTerminalTabStop、TerminalPane.vue watch/onMounted、TerminalRegistry input callback。

## UIの規範との突き合わせ
- [WAI-ARIA modal dialog](https://www.w3.org/WAI/ARIA/apg/patterns/dialog-modal/): open時に内部focus、Tab循環、Escape取消、閉じたら起点。削除は安全な取消を初期focusとする。
- [HTML dialog](https://html.spec.whatwg.org/multipage/interactive-elements.html#the-dialog-element): showModal/close/cancelとbrowserのmodal/inert処理を使える。自前overlayへキーが漏れるリスクを減らせる。
- 固定参照LoginView.vueはform submit/label/password/busy状態と理由別errorを持つ。旧token URL/OTP/旧認証fieldは新APIの通常機能ではないためコピーしない。
- [WAI-ARIA tabs](https://www.w3.org/WAI/ARIA/apg/patterns/tabs/): tablistを使うなら左右/Enter/Home/Endとfocus回復が必要。最初のworkspace一覧を通常のbutton listにすれば、この別widgetを偽装せずTab/Enterで操作できる。designで一覧を選択する。
- 端末は通常Tabをappへ送るためUIへfocusを戻す明示したshortcutと可視操作説明が必要。Ctrl+Shift+MでUIへ戻る案をdesignで確定し、IME中に横取りしない。これは新たなユーザー判断を要する運用変更ではなく基本UIの実装判断。

## 影響範囲
新Vue package/client/render/input/components/tests/build assets、Rust terminal snapshotのhost palette/limits、WS inputとexisting fence、Rust static配信、current smoke/browser E2E/docs。親T6全体の画像/フォーム等を完成扱いしない。

## 実現性 / リスク
公開xterm APIで描画・選択・IMEの再利用は可能（F3実測）。更新ごとの全履歴再parse/全resetは避け、変化行/scrollから差分を作り、geometry/reflowや再接続だけ全snapshotから作る。公開write callback後にACKし、inputはcommit済modeとcurrent connection/runへ送る。Unicode providerの固定APIはupstream交換時にprobeを再確認する。正式性能は後続で未測定。browserで受け取れないOS予約キーや実機IMEすべての保証はしないが、受信したcompositionの二重送信は検証する。

## 実装アンカー
- A1: crates/terminal/src/render.rs RenderSnapshot/RenderCache::capture、events.rs State.context、lib.rs Config::size — current host palette/limits observation。
- A2: crates/server/src/runtime/ws.rs Request/run、http.rs websocket、panes/mod.rs Operation::Input、lifecycle.rs ClientLease::grant — current WS raw入力routeとadmission。
- A3: crates/server/src/runtime/http.rs router/admit、src/runtime/mod.rs Shared — Rust static asset配信（現状assets配信なし）。
- A4: frozen packages/web/src/components/LoginView.vue/TerminalPane.vue、term/TerminalRegistry.ts/useTerminalSurface.ts/styles/uiStyle.css/terminalFonts.css — 機能/操作/appearance参考。旧API importは再利用しない。
- A5: pinned @xterm/xterm typings/xterm.d.ts、src/common/input/UnicodeV6.ts、src/browser/CoreBrowserTerminal.ts、CompositionHelper.ts — public widget APIとnative row表示adapter。
- A6: scripts/native_ws.py、server/tests/terminal_stream.rs、.aidev/conventions/e2e-observe-browser.md — current wire consumer/fixture/bounded ACK/実browser観測。
- A7: 新web/の具体file名は未作成（designで確定）。actual browser engineはPlaywright1.63.0/Chromium cache1243を使える。

## 実装時の注意
元repo/frozen node_modulesをインストール/変更しない。新packageはtask folderへ独立installする。Nodeはbuild/testだけでRust backendの代替にしない。static配信はcompiled whitelistだけでFS汎用readerを作らない。new tokenをURL/storage/consoleに書かない。ACKはtransaction commitと画面適用後のみで、旧inputを再送しない。negative源改変は他のbuild/test/reviewerと重ねない。UI完成判定はbrowser側の描画/DOM/framesから行う。

## designへの申し送り
採用候補はVue+公開xtermをcurrent cellの表示/入力widgetとして使う構成。backendはnative host palette/limitsとWS入力を直接公開、compiled asset whitelistをRustから配信。Rust側を旧Vue wireに合わせない。dialogsはnative dialogを使用しUI規範を受入へ結線する。product file数は35程度以内を目安にtask commitで刻む。
