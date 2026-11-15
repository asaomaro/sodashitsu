# 計画: native Vue画面からの日常端末操作

## 方針と分割
full/autonomousの通常tasks、root実装/一次照合。product40〜45file程度（compiled asset/license/test込み）の中規模結合なのでsubtask分割なし。4段階local commit、途中pushなし。T1〜T3は状態/入力/安全の重要taskcheck、T4 test/docsはcrossへ。全体fresh final/修正再reviewとcommitted外部smoke必須。親T6全体の画像等は未完了を維持する。

## 作業順序と依存
Rust current producer→browser typed model/transport→Vue/public widget/static配信→実browser受入。単にAPI一致ではなく画面と実PTYの両側を確認する。旧API adapter/Node backend/初回移行は作らない。

## リスク / 点検
Native palette/limitsのdrift、raw input chunk/queue/accepted結果不明、connection/run fence、strict transaction/base/UTF8/row辞書/ACK、IME/selection/copy/scroll/alt差分、glyph/URIから制御注入しないこと、dialog/shortcut/focus・狭幅、static whitelist/CSP/credential漏れ、handler/timer/observer解放。回帰修正はfix-only revert→再buildnegative→exact bytes/SHA復元→再buildpositiveを単独で行う。

## タスク
- [x] T1: Rust current host情報とWS入力を公開する
      対象: crates/terminal/src/render.rs/lib.rs、terminal/tests/render.rs、server runtime/ws.rs/http.rs/mod.rsとtests/terminal_stream.rs、scripts/native_ws.py（research A1,A2,A6）
      依存: なし
      AC: AC1, AC3, AC4, AC5
      点検: taskcheck対象。現QueryContext palette/Config limits、same_display、canonical raw bytes8KiB/16KiB wire・rate/queue、same-session connection/run/失効/accepted outcome_unknown、current consumer直接更新、scoped正負と全consumer compile
      進捗: current host palette/limits、WS raw入力・rate/limitとaccepted outcome_unknownを実装。scoped20成功、workspace static/clippy/fmt、release HTTP/WS+HTTPS/WSS、T1独立点検0件。
- [x] T2: browserのcurrent typed model/clientを実装する
      対象: web/package.json/pnpm-lock/tsconfig/Vite、web/src/protocol.ts/client.tsとunit、node_modulesはignore（research A6,A7）
      依存: T1
      AC: AC1, AC2, AC3, AC4, AC5
      点検: taskcheck対象。strict envelope/UUID/run/base/sequence/row layout/style/UTF8/transaction bounds、pending→commit辞書、request/epoch/input queue・unknown/no replay/auth/reconnect/旧run破棄の有意なunit、Node build/testだけ
      進捗: current strict model/client、bounded/epoch/run入力所有とatomic renderer ACK、unit48/typecheck成功。T2独立点検R1 1件修正→R2 0件、fix-only正負/SHA復元を保管。
- [x] T3: Vue画面・端末widgetとRust固定assets配信を結線する
      対象: web/src/main.ts/App.vue/terminal.ts/keyboard.ts/style.css/components、public logo/font/license、dist HTML/JS/CSS、server runtime/assets.rs/http.rs・配信試験（research A3,A4,A5）
      依存: T2
      AC: AC1, AC2, AC3, AC4, AC5, AC-I1, AC-I2, AC-I3, AC-I4, AC-I5
      点検: taskcheck対象。public xterm/native幅/SGR/差分/history/alt/viewport/copy/IME/native input modes、dialog/keyboard/focus/狭幅、current real shell、static whitelist/CSP/traversal/credentialsとNode不要起動。package build/typecheck、関連unitとbrowser起動/screenshotの実観測
      進捗: Vue画面/public widget/native入力と固定embedded assetsを結線。unit62、型/build、Rust assets unit/実HTTP/clippy/fmt/release、実browser Unicode/IME/clipboard/狭幅を確認。独立R1 2件修正→R2 0件。fix-only負対照と復元をresearch保管。
- [x] T4: browser全体/実process境界・手順・外部検証を整える
      対象: web/playwright.config.ts/tests/browser.spec.ts、scripts/smokeと--web browser smoke、docs、親tasks/progress、実browserで検出したApp.vue confirm後のfocus修正、client.ts retry予算/未送信入力の結合と対応unit、TerminalPaneの初回paint入力準備/終了後操作とstyle（research A6,A7）
      依存: T3
      AC: AC1, AC2, AC3, AC4, AC5, AC-I1, AC-I2, AC-I3, AC-I4, AC-I5
      点検: 当初test/docのみで単独省略予定だったが、実browserで削除後focusのproduction不具合が見つかったためT4 taskcheckも実施する。隔離serverとbrowser側DOM/screenshot/frames・実PTY結果で検証。callback/IME二重/キー漏れ、色/幅/scroll/選択/copy/paste、作成取消/削除focus、disconnect/別tab/auth/limit/unknownと通常restart、狭幅。全consumer static/release/committed外部smokeはtest工程、fresh finalはreview工程で実施し、未検証を完了扱いしない

T4実装完了: frontend63/実browser9成功、Rust default53+auth17とworkspace静的検査成功。T4 R2指摘は修正しcross R2再点検0件。外部committed smokeはtest工程、fresh finalはreview工程で承認前に実施する。

最終review R1差し戻し: T2のwide/continuation列対応を補強し、unit正負と実browser不正frame ACK禁止/通常wide-wrapで検証する。taskcheck/crossは各2回上限済みのため、修正の独立再点検はfresh final R2で実施する。

最終R1修正実装: frontend67/実browser10/terminal52/server70成功、source/配信asset一致とfrontend/producer別の負対照・exact復元を確認。producer追加差分T1 R2は0件。再test/最新commit外部smoke→fresh final R2へ進む。
