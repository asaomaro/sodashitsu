# 調査: 表示面の配置と再利用

## 調査の問い

作者の指定・利用者の選択・保存と表示計算をどこで扱うか。現在Rustの表示所有と本文寿命を保って配置できるか。固定TSのロジックから再利用すべきものと、互換・不具合の再現になるものは何か。通常ブラウザーとWebView・遠隔・独立TUIの境界、キーボードとフォーカスをどう検証するか。

## 判明した事実

固定TS参照は `/workspaces/sodashitsu-main-live-assistant-agents`、HEAD `176b20258b2082fa92b70abebc07e08e3023caef`。rootが実コードと文書を直読し、作業ツリーが不変更であることを確認した。以下のTSパスはこの参照からの相対位置。現在Rustのパスは本リポジトリからの相対位置。実装判断は後半の申し送りと区別する。

- F1: TSはpanelのdock right/left/top/bottom/float、bandのedge top/bottomを検証し、異なるkindへの指定を拒否する。`packages/protocol/src/display.ts:91,134,359`。Rustの共通Set parserはcollapsedを持つがdock/edgeはない。CLI・拡張の双方がそのparserへ到達する。TSのCLIは旧serverにlayout指定を外す枝も持つが、これはcurrent-onlyのRustには不要。`packages/cli/src/commands/display.ts:378–400`。`crates/display/src/wire.rs:11,50`、`crates/server/src/runtime/pane_invocation/display.rs:183`、`runtime/displays/ports.rs:12`。
- F2: TSの配置記憶はブラウザー側。面はpane/kind/name、同名の置き場所はkind/name、側サイズはpane/sideを鍵にする。面256、同名64、側128、保存サイズ96〜8192、浮動rectの各数値は有限・最大8192。`packages/web/src/display/displayPrefs.ts:18,47,70,99`。この鍵にはマシン・拡張所有者が含まれず、現在マシン以外のpaneを掃除する限界も文書に明記されている。Rustの所有者と接続先へそのまま写すべき根拠ではない。
- F3: TSの優先は面の選択→同名の置き場所→作者の指定→設定。閉鎖後も同じpane/nameの記憶を再利用する。利用者が一度も開いていないfloatは作者指定だけでは開かない。開くと初期rectも保存し、その後の作者size更新で動かさない。`displayPrefs.ts:234–349`、`store/display.ts:400–479`。右幅のlegacyWidths読取、未知値の旧画面capsへの丸め、旧prefs keyは旧版向け処理であり本体へ移植しない。`displayPrefs.ts:210,234,318`。
- F4: TSは純粋な割付け関数へ本体寸法・セル寸法・面・選択・側サイズ・rectを渡す。帯の合計は本体高の1/3、トレイ専用行24px、左右panel最小160px、上下96px、端末40列/10行を目安にする。左右・上下の合計が入らなければ縮め、一方を自動でたたむ。自動の縮小は保存しない。`display/displayLayout.ts`、`display/paneDisplayLayout.ts:30,142,185–367`。
- F5: 同じ側のpanelは一枚を選ぶタブ。選択・移動先を更新し、選択された本文だけが載る。浮動面のgeometryは端末領域内に丸め、最小240×120・内側4px、初期6割・24pxずらし、キー移動16/Shift64px。窓の位置・サイズ変更はiframe自体を移さずstyleを変える。`paneDisplayLayout.ts:208–340`、`floatGeometry.ts`、`components/DisplayFloat.vue:28–134`。
- F6: TSのdock D&Dは6pxで開始、四辺の22%の領域を使い、floatは中央、浮動→dockは縁16px。ドラッグ中のキーは止め、Escape・pointercancel・捕捉喪失・対象交換・部品破棄で取消する。`display/dockDrag.ts`。浮動キー調整は矢印、Enter確定、Escape取消、Tab/外への焦点移動で確定し、保存前の生存する焦点へ戻す。`components/DisplayFloat.vue:188–348`。
- F7: TSの操作入口は面の見出し、トレイ、表示一覧メニューとprefixキー。見出し上のEscapeは端末へ戻る。折りたたみ・移動の前後で生存するfocus先を確保する。浮動表示の出現・前景化だけではiframeへ焦点を渡さず、操作中の面を後から出た面で覆わない。`components/DisplayPanelHead.vue:100–150`、`DisplayFloat.vue`、`display/floatGeometry.ts:133–174`、`docs/display.md:134–208`。
- F8: TSは狭いモバイル幅のpanelに別のdialog sheetを持ち、side splitterを出さない。`packages/web/src/mobile/MobileDisplaySheet.vue:10–45`。現在Rustは別sheetを持たず、pane containerが420px以下で縦並びにする（PaneViewの520px判定はapp主面用であり別）。既存の実Node SDKブラウザー試験は390pxでも本文を直接操作する。単に40列の計算だけを写して全panelを操作不能にすると退行する。`web/src/components/PaneView.vue:24,47–56`、`web/src/style.css:36–37`、`web/tests/display-browser.spec.ts:23`。
- F9: RustのOwnerInfoはrun_id・extension_id・scope(user/project/pane)、Metadataはpane/id/versionを持つ。pane作者はextension_idなしでscope pane。操作の有効性は現在のrun/versionと権限で検証する。配置を再利用する安定鍵と、古い操作を止める世代は別物である。`crates/display/src/model.rs:32–122,325,429`、`web/src/displays.ts:48`。
- F10: Rust DisplayClientは管理世代・subscription・metadata id/versionを照合する。collapseのMapは現在の表示IDについてだけ保持し、一覧から消えると捨てる。attach.closeは現在slotをreplaceし、古いrendererと登録を閉じる。closed→readyの順はserver-resource queueで保つ。`web/src/display-client.ts:95–209`。保存済み選択、geometryによる一時非表示、利用者のcollapseを同一の状態へ混ぜない。
- F11: 現在Rustの普通の面だけを `ordinaryFaces` が選び、AppPrimaryとAppViewHostは独立した配置・所有を持つ。新layoutの既定を登録済みappの主面や明示ビューへ適用してはならない。`web/src/app-views.ts`、`components/PaneView.vue:21,37–56`。TerminalPaneはrunをkeyにし、既存fitは描画したsnapshotと実セルから列・行を計算する。`components/TerminalPane.vue:148–174`。
- F12: Rust WorkspaceSessionはremote時DisplayClient/DisplayFocus/appsを作らない。現在のdisplayAnchorsは可視paneとtab-viewアンカーであり、全保存paneの集合ではない。表示から外れたことをpane消滅と判断すると、タブ切替だけで記憶を消す。`components/WorkspaceSession.vue:359–365,1090–1092`。remoteの新規表示配信は本workに含めず、切替時は現在の世代を破棄する既存境界を保つ。`web/src/App.vue:77,178–204`、`machine-model.ts:21–48`。
- F13: serverのpreferences.jsonはscript_html_enabledだけを持つ厳密・上限付きの通常保存であり、面のlocal配置保存ではない。`crates/server/src/runtime/displays/settings.rs:20–56`。ブラウザー内の端末ファイル選択はlocalStorage読書失敗時にメモリで保持する例を持つ。`web/src/terminal-file-preferences.ts`。表示設定の権限確認と、ブラウザー内の配置の記憶を混同しない。
- F14: Linux `soda-desktop-webview` はGTK/Wryで通常のURLを開き、Vueはserverの同じassets。hostはincognito(true)で起動するため、通常ブラウザーと同じ永続storage寿命とは断定できない。新OSウィンドウを作らず既存hostで描画・入力を確認する材料になる。`crates/desktop-assistant/src/webview_main.rs:19,120–148`、`Cargo.toml:19–31`。既存実機の道具は `scripts/smoke_desktop_webview.py`、clipboard版もある。
- F15: backendを実際に通すCLI・SDKの試験は `web/tests/pane-display.spec.ts` と `display-browser.spec.ts`。`fixtures/display-ui.ts` は実Vue/FrameHost/DisplayClientだがtransportが明示的fakeであり、サーバー権限の受入根拠にはならない。`web/tests/fixtures/display-ui.ts:1,44–54`。実際の埋込assets一致検査と固定binを使う経路は既存harnessにある。

## UIパターンの比較

- [WAI-ARIA APG Menu Button](https://www.w3.org/WAI/ARIA/apg/patterns/menu-button/)をrootが取得。Enter/Spaceで開き、項目へ焦点を移す入口と、開閉状態・メニューとの関係を表す属性を示す。現在TSの見出しメニューはこの入口に対応する。新Rustでも通常のbuttonとメニューの操作・焦点復帰を一組として扱う材料になる。
- [APG Window Splitter](https://www.w3.org/WAI/ARIA/apg/patterns/windowsplitter/)をrootが取得。可変境界の矢印操作、最小・最大への移動、向き・値・対象の属性を説明する。ただし同ページにはパターンのレビューが未完了との注記があり、完全な実装標準として断定しない。TSの方向別16/64pxと指定サイズへ戻す操作、現在Rustのペインresizeを比較材料とする。
- 浮動表示はTSの非modal dialogと明示的なキー移動モードが参照例。端末と同時に使うため、通常時のmodal focus trapは適用しない。設定等のmodalが開く場合と、非modalな窓・メニューの取消をdesignで区別する。

## 影響範囲と実装アンカー

- A1: `crates/display/src/{wire,model,types}.rs` — strict Set、OwnerInfo、Metadataとkind/size。追加author指定と共通の検証・通知。
- A2: `crates/sodactl/src/pane_display.rs`、`crates/protocol/src/pane_invocation/display.rs`、server `runtime/pane_invocation/display.rs`・`runtime/displays/{ports,view,mutations}.rs` — CLI/ペイン/拡張と管理の現在契約。SDKはgeneric callであり別DTO基盤を新設しない。
- A3: `web/src/displays.ts`、`display-client.ts`、`components/Display{Surface,Frame}.vue`、`display-focus.ts` — metadata・本文登録/回収・collapse・フォーカス。配置記憶のcontrollerは現状未実装。
- A4: `web/src/components/PaneView.vue`、`app-views.ts`、`components/{AppPrimary,AppViewHost,TerminalPane}.vue`、`style.css` — 普通の面とappの分離、端末runと寸法、狭幅。
- A5: `web/src/components/WorkspaceSession.vue:359,1090`、`web/src/App.vue:77` — ローカルのみの管理、可視paneと全stateの区別、接続先の寿命。
- A6: `web/src/components/DisplaySettings.vue`、`terminal-file-preferences.ts`、server `runtime/displays/settings.rs` — ローカル配置の既定とserverスクリプト許可を混ぜない。永続配置の新規実装箇所はdesignで定める。
- A7: `web/tests/{pane-display,display-browser,display-ui,apps-ui}.spec.ts`、`web/tests/{displays,display-client,display-focus}.test.ts`、`scripts/smoke` と `smoke_desktop_webview.py` — 実backendと部品契約、隔離起動とWebView。
- A8: 固定TSの `display/{displayPrefs,displayLayout,paneDisplayLayout,floatGeometry,dockDrag}.ts`、`components/{DisplayPanelHead,DisplayFloat,DisplayTray}.vue` — 配置・サイズ・取消の既存アルゴリズム。参照する際はcurrent契約と所有へ適応し、legacy幅・旧保存の読み替えを移さない。

## 実現性 / リスクとdesignへの申し送り

既存VueとRustの同じ管理経路で実現でき、新しいJS実行基盤やOSウィンドウは不要。順序・境界・geometryはTSの純粋関数を起点とし、現在の型と所有へ適応する。UIだけの変更でも本文寿命・入力・保存は壊れやすいため、共有契約とレイアウト/所有のtaskcheck、全体crossとfresh finalを残す。

- 保存はブラウザー単位のcurrent形式とし、TS旧prefsの読取や移行は作らない。安定鍵にはRustの所有者を区別する。接続やrunの有効性を記憶の鍵だけで代用しない。同名の置き場所を再利用する範囲は、異なる所有者へ混入しない形でdesignに明示する。
- 使用可能な領域と一時的な自動縮小は純粋計算に分け、保存済みの選択を変更しない。狭幅は既存390pxの利用可能性を保つ経路を設計し、TSの40列だけを移して本文へ到達不能にしない。
- 登録済みappの配置、冷却・スクリプト許可・既存の焦点保護、端末のrunと配布の本文隔離を維持する。隠れた面の本文を回収し、再表示時は現在の版だけを取得する。影響しない面のframeを作り直さない。
- AC5の接続先切替は新規遠隔displayの実装を意味しない。ローカル配置をremoteへ混入させず、ローカルへ戻ったときに再利用する現在の境界を検証する。
- ブラウザーでの再読込・通常再表示を正式な保存受入とする。WebViewは共有Vueの通常表示・操作の結合を検証し、incognito host再起動後の永続保存を受入済みにしない。他OS・TUI文書窓・遠隔配信は未検証範囲として区別する。
