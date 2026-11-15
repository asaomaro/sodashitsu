# 設計: native Vue画面からの日常端末操作

## アーキテクチャ概要
```mermaid
flowchart LR
 R[Rust HTTP static whitelist] --> V[Vue shell]
 V --> C[Current client / auth / epoch]
 C --> M[Validated transaction model]
 M --> D[Native display adapter + xterm public widget]
 D -->|write complete ACK| C
 D --> K[Keyboard / IME / text paste]
 K -->|bounded current WS pane_input| C
 C --> H[Native Hub / grant / run fence]
 H --> P[PTY + single native parser]
 P --> M
```
serverが唯一のapp VT parser。xtermはnative確定cellを描画し、serverへ旧profile/旧wireを導入しない。frontendのbuild/test Nodeはruntime backendではない。

## コンポーネント / モジュール
- terminal current observation: RenderSnapshotへhost_palette/limitsを出す。QueryContext/Configから取得して同じcurrent値をqueryとUIで使う。snapshot共通row budget/同一表示判定は維持。
- server WS input: pane_inputのcanonical base64url/raw8KiB/16KiB wire/入力240毎秒と既存Hub/ownerへ直接接続。query20毎秒/ACK1件/3秒と区別。accepted結果待ち不明はoutcome_unknown、replayなし。
- web/src/protocol.ts: JSON strict schema、sequence/base/row dictionary transaction、payload/time bounds。old-reader/別名/任意defaultなし。
- web/src/client.ts: auth/session/HTTP operation、WS request tickets/epoch/connection/run/再接続、bounded input queue、current status/document。transport失敗後のaccepted結果不明と未受理を区別する。
- web/src/terminal.ts: xterm public adapter。native row text/layout/styleから表示用制御を生成、変化行/scrollを差分paint、reflow/reconnectでは全state再構成。Unicode provider/選択copy/viewport/ACK完了を所有。
- web/src/keyboard.ts: native modeに応じた標準kitty key/up/repeat/確定text encoder。legacy通常キーはwidget、composition未確定を送らない。OS予約keyの生成なし。
- Vue components: App/WorkspaceShellがcurrent selection/pending mutation/errorを所有。LoginViewはcredential入力だけ、Modalはnative dialog/focus回復、TerminalPaneは選択paneのrenderer lifecycleとfocus/resizeのみ。
- server assets: web/distの固定HTML/JS/CSSとpublic logo/font/licenseをinclude_bytesで埋込み、固定path whitelistをRouterへ追加。pathやqueryからFSを開かない。public assetだけを配信、auth dataはcurrent APIだけ。
- build/test: web/package.json/lock/tsconfig/Vite、追跡dist、unitとPlaywright。Vite public fileはbuildコピーを抑え、Rustがpublic元assetを直接埋込む。dist重複fontを作らない。root scripts/smoke --webを追加しrelease/browser起動を継続検証する。

## インターフェース / データモデル
詳細はdesignが正典。host_paletteはRGBのforeground/background/cursorと256entry、limitsは現在Config由来のdimension/visible/cell/scrollback上限。native input bytesはbase64url no-padでdata_base64 field、同一socketのgrantと指定runだけへ送る。UI modelはimmutable current + pending changed row参照、commitで辞書を現在参照だけへ置換する。semantic row keyはopaque、UUID/run/sequenceと混同しない。

## 処理フロー / シーケンス
1. Rust URL→embedded Vue assets、session照会→未認証ならlogin form。POST成功→WS welcome CID→state/status→選択pane購読。
2. begin/rowsを検証してpendingへ保持、commitでnext modelを確定→renderer差分write→完了callbackと同一epoch/runを確認してACK。未完了更新は最大1件。
3. focus中のキー/確定IME/paste→current mode encoder→bounded queue→同CID/runのpane_input。未受理/結果不明を通知し再送しない。
4. dialog UIはPTY inputを遮断。accepted create/delete/stopはroot pendingで保持し、dialogを閉じても結果観測を続ける。未送信cancelはserver無変更。
5. disconnect/logout/run変更で旧queueとpending paint ACKを無効化。session確認→有界reconnect→現在status/runのsnapshotを取り直す。exited/not_runningは入力を止め、startで新runを明示する。
6. renderer unmountはobserver解除/handlers/resize timer/terminalを破棄。serverは既存last observer wakeでcacheを解放しPTYは継続。globalstopは既存accepted intent/IO/子/leaseの所有を維持する。

## 設計判断
public xtermでIME/選択/マウス等の既存能力を使い、独自DOM/canvas端末の全面再実装を避ける。reset一辺倒を避け、current key/bodyを旧Node protocolへ変換しない。HTML dialog/普通のbutton listとterminal→UI shortcutを使いfocus経路を明示する。host palette/limitsとWS input追加は通常current製品APIでありcompatibility shimではない。

## tasksへの申し送り
通常tasksを4段階local commitで進める。T1 Rust情報/WS input、T2 browser protocol/client、T3 Vue/terminal/static assets、T4 browser全体/手順。T1〜T3は状態/安全/入力重要taskcheck、T4 test/docsはcross。productはおおむね40〜45file（generated assets/license/testを含む）まで、アプリ機能の拡張はこのsliceへ混ぜない。小〜中規模の結合workなのでsubtask層は使わない。画像等の親T6全体は未完了のままにする。
