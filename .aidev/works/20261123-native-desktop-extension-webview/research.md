# 調査 · 操舵室WebViewからの拡張表示と実行

## A1 · 固定TypeScriptの責務

`176b20258b2082fa92b70abebc07e08e3023caef` の `packages/desktop-assistant/src/main.ts` の会話操作は、専用セッション・手元ウィンドウの寿命、allowPluginViews/allowPluginActions、再確認を経て操舵室パネルを開く。 `panelClipboard.ts` とその試験は、通常のWebパネルを占有するオリジンへだけ専用の機能を届ける。既存の操舵室パネルでの拡張表示は、会話のデバイス固有アクションと別の入口。

## A2 · Rust版で使う既存機能

`crates/desktop-assistant/src/webview_main.rs` と `docs/desktop-assistant.md` は、数値ループバック専用の実GTK窓、隔離されたWebKitデータとナビゲーションを扱う。 `scripts/smoke_desktop_webview.py` は実X11のAT-SPIを使い、通常のログイン、画面、別端末の継続、WebKitとWSの開閉を確認できる。認証済みの操舵室内の拡張には通常配布Vueを使う。

`web/tests/apps-integration.spec.ts` は本物のRust/Node SDK示例と通常の拡張登録・アプリカタログ・プロジェクトの選択・確認操作・独立iframeを接続する。Rustの `crates/extension-sdk/examples/app.rs` とNodeの `packages/extension-sdk/examples/app.mjs` は共通の操作と視覚上のカウントを持つ。 `docs/extensions-trust.md` と `crates/server/src/runtime/apps/catalog.rs` は、プロジェクト登録を認可し、対象の現在run・表示顔をアプリの操作に使う。

## A3 · 運用と切断を測る既存の道具

`scripts/smoke_desktop_webview.py::trace_browser` は専用ウィンドウの管理WSの寿命を観測し、`desktop_accessibility.py` は画面とボタンを読む。拡張ガイドの現行REST/sodactlで準備と失効を行い、閾値の固定時間を成功条件に使わず、見えている新旧のカウントと実子の所属を照合できる。

## A4 · WebKitの初回実機で見つかった差

WebKitGTKは、opaque sandboxにある静的表示のHTMLを読んだが、従来の CSP の `script-src 'self'` がそのHTMLからの固定外部スクリプトを許さなかった。画面枠が残り、実ボタンはアクセシビリティに出なかった。隔離中継で固定バンドルだけをHTMLの本文へ置き、実バイトのSHA-256を限定許可にした診断では、実カウントとボタンが見えた。それ以外のスクリプトや同じオリジンへの権限を与えられる必要はなかった。
