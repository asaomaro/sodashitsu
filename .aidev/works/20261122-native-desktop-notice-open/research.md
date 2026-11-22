# 検討メモ · Linux待機通知からの専用窓起動

前提は `20261122-native-desktop-notice-decisions` と `20261122-native-desktop-agent-webview` の受け入れ。現行の待機行から「端末を開く」を選び、起動対象を通知所有の同じワークスペース・ペイン・runに結び付ける。閉じた通知・置き換わった待機・再接続と認証失効では古い操作を破棄する。通常の別窓や通知の状態はユーザー操作に連動して分離する。

固定TypeScript `176b20258b2082fa92b70abebc07e08e3023caef` の `packages/desktop-assistant/src/main.ts` 1605–1640行は `assistant.source` 照会後に通知・窓・元接続を再検証して `openPanel` を呼ぶ。Rustの管理WSで同じ安全条件を扱う `notification_current` は `crates/server/src/runtime/ws/notifications.rs` と `web/src/client.ts` / `WorkspaceSession.vue` で使用済み。`notifications::live::LiveNotice` は `Target{workspace_id,pane_id,run_id}` と通知 `Notice{notice_id,kind}` を所有し、ビューは現在識別子を短縮表示する。ランチャーまで通知IDを内部で保ち、ユーザー起動に合わせて管理WSから現在性を照会する。

候補は既存 `notices::receive` の同じ認証済みWebSocketに、サイズ制限したユーザー操作メッセージを追加する。通知の表示と異なる接続や異なる表示世代に結果を引き継がない。選択操作は通知の解消とは別で、対応済みを暗黙に書き換えない。同じrunの端末専用窓へは、既存WebView CLIのローカルURLと3UUIDだけを渡す。一時認証を維持し、`SODA_SESSION` を子へ渡さない。

伴うプロセスはGTKにリンク済みのGIOが持つ `SubprocessLauncher` と非同期待ちを候補にする。ネイティブ通知はWebKitへリンクしない。起動前に実行ファイルは通知バイナリの隣の配布ファイルを検証する。窓は所有期間を独立させ、親終了でも使用中の端末窓が続くかを実ウィンドウで検証する。

テストは隔離GTKと実WebKit、二つの実PTYを使用。通知操作を実画面から実行して選択以外に入力が届かないこと、現行照会を保留して状態・run・接続を変えてから再開しても子が起動しないこと、通常はWebKitプロセスが存在しないこと、認証値の非伝達を実プロセスで観測する。
