# 調査 · VueからWebプレビューヘルパーを自動起動する

## F1 · 固定TypeScript版の振る舞い

参照は `/workspaces/sodashitsu-main-live-assistant-agents` の `176b20258b2082fa92b70abebc07e08e3023caef`。 `packages/web/src/components/WebPreview.vue` で許可後の開始と再試行を行い、現在の機器・表示・世代が一致するときだけ結果を表示する。 `packages/web/src/store/viewerTabs.ts` は直接開始を試し、認証要件の応答を受けたらPC確認の照会、ブラウザー確認、証明付きの再試行を行う。停止と操作接続の交換は保留中の確認を取り消す。 `packages/web/src/preview/helperProbe.ts` はループバックURL、親の権限委譲、postMessageの送信元ウィンドウ、Origin、メッセージの型、発行IDと秘密を照合し、完了・中止・期限でiframeを除く。

## F2 · Rust版の既存Vue

`web/src/components/WorkspaceSession.vue` は現行runに対して開いた一つの表示を、`Client` と画面の世代に結び付ける。 `PreviewViewer.vue` は明示的なWatch、30秒ごとの更新、Unwatch、アプリを開いて受理する流れを持つ。 `web/src/App.vue` は別の機器を表示中も、操作元の認証済み監視 `Client` と `MachineTransport` を保持する。 `MachineTransport.rebind` は同じ `scope_id` に別の物理接続を結べるため、開始時は `identity.connection_id` の代わりに現時点の `transport.connection` と `environment.binding()` を照合する。既存CSPは `http://*.localhost:*` のiframeを許可する。

## F3 · Rust制御の契約と手動切替

`crates/protocol/src/web_preview/controller.rs` のローカルの開始・確認・停止は、その表示を許可した同じ管理WSで呼ぶ。SSH先はAの操作WSで `preview_helper_bind` を呼び、BのWatchに連携値を添える。開始・確認・停止ではAの同じWSに `machine_id`、`scope_id`、`connection_id`、`view_id` とBが採用した `viewer_id` を渡す。普通の手動ヘルパーは連携付きの表示にattachできない。自動から手動へ切り替える場合、まず連携付きWatchを解除し、新しい表示IDで連携値なしのWatchを受けてからコマンドを表示する。停止や取り消しの操作は、そのとき保持していたWSと表示を使い、再接続したWSへ送らない。

## F4 · 検証資産

`web/tests/machine-pane-questions.spec.ts` の疑似WSで、許可の前に送信がないこと、接続交換後の旧表示、手動経路を観測できる。固定スクリプト `scripts/smoke_web_preview_gateway.py` はChromium、実OpenSSH、A/Bの上流アプリ、PTYを組み立てる。既存のVue配布を通る確認と、接続元が直接開始を許されない実PC確認を組み合わせられる。

## F5 · CLIの現行認証

`docs/sodactl.md` では、操舵室Aの同じURLと `SODA_SESSION` を使う。 `--machine` はSSH先を選ぶ場合だけ指定する。ブラウザの端末からログインする説明には、CLIの現行の対話入力と環境変数を使う。
