# 調査 · Linuxのエージェント専用WebView

## 参照したTypeScript版

固定 `176b20258b2082fa92b70abebc07e08e3023caef` の `packages/desktop-assistant/src/main.ts` 877–932行では、Electronの外枠とサーバのWebContentsを分け、サーバの通常オリジンを開く。同じファイルの1605–1640行では、通知を持つ接続に現在の対象を照会し、ワークスペース、ペイン、エージェントインスタンスを確認してから窓を開く。

同じ固定版の `packages/web/src/actions/assistantPanelLink.ts` と `assistantPanelGuard.ts` は、起動時の構造化フラグメントを検証し、接続・所属・エージェントの一致で表示と入力を制御する。異なる端末へのフォールバックを避け、元の画面経路を再利用する部分を踏襲する。固定版の `packages/e2e/src/specs/assistant-response.spec.ts` には、対象が見つからないときの表示を含む実ブラウザーのケースがある。

## Rust版の使える経路

- Linuxの `crates/desktop-assistant/src/webview_main.rs` は数値ループバック、通常のVueログイン、同一オリジンの移動と個別WebKitの回収を実装済み。ウィンドウごとのWebView認証を維持できる。X11画像のボタンは同じオリジン・トップレベル文書の端末を利用する。
- `web/src/client.ts` の `view` と `reconcile` は、現在の認証接続で対象の状態を読み、現在のrunだけを購読する。状態から消えた端末は `publish` で失効し、更新の描画を確認した後で初めて入力を有効にする。`input` と `inputClipboardImage` は同じ実行・接続をキューに結び付ける。
- `web/src/components/TerminalPane.vue` の既存部品が端末描画、通常キー、IME、画像貼り付け、サイズ通知を持つ。`WorkspaceSession.vue` の `selectWorkspace` は通常操舵室向けの選択・切り替えであり、対象のrunを固定しない。専用窓では端末部品と既存Clientを使い、選択画面・別の実行へ移る経路を持たせない設計が可能。
- `crates/desktop-assistant/src/notices.rs` の通知行は固定ワークスペースの `pane_id` と `run_id` をすでに保持する。ユーザーが開く一つの実行を表す識別子として同じ組を使用でき、後続のGTK通知連携で再利用できる。

## 不確実性と検証

- 認証より前に対象を照会してしまうこと、状態取得から購読開始の間にrunが交代すること、普通の操舵室の自動再接続が専用窓も別runに切り替えることが主な危険。ワークスペース所属、run、描画、接続を別に観測し、同じ接続が認めた対象だけを購読する。
- 通常のログイン方式はすでに実WebKitGTKで実証済み。専用窓では実PTYを二つ作り、両方の受信、管理WSで購読したID、再接続や終了後の子プロセスを照合する。
