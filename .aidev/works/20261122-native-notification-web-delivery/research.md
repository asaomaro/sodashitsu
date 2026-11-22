# 調査 · 操舵室Webの待機通知を届ける

固定参照は `/workspaces/sodashitsu-main-live-assistant-agents` の `176b20258b2082fa92b70abebc07e08e3023caef`。現行Rustの通知は新規環境のUUIDを使う。

## F1 · 固定TypeScript版の配信元

`packages/client-core/src/notify/policy.ts` の `routesFor` と `shouldQueue` は、フォーカスあり・対象ペイン表示中を抑止し、フォーカスあり・対象ペイン非表示はトーストだけ、フォーカスなしは有効設定に従う。初期値はトーストを有効、OSを無効。 `MAX_QUEUED` は8件で同じペインの古い表示を先に回収する。 `packages/web/src/notify/NotificationController.ts` の待機イベントは配信より先に現行の出来事と共有判断を確認し、閉じる対象は各経路が所有した表示で照合する。 `policy.ts` の旧版の文字列キーをRust版に組み込む必要はない。Rustの `LiveNotice` は確定したワークスペース、ペイン、run、待機UUIDの組を持つ。

## F2 · ブラウザーOS通知

`packages/web/src/notify/DesktopNotifier.ts` は `Notification.permission`、利用者操作からの `requestPermission`、タグ付きの実通知を組み合わせる。後から届く古いcloseが同じタグの新しい登録を消さないよう、登録した実オブジェクトを比較する。APIが見えていても生成が失敗する環境がある。既存固定版の `packages/web/src/components/SettingsDialog.vue` は設定を開く時やフォーカス復帰で許可を読み直す。現行のBrowser通知も同じ所有と契機を使い、古いクリックの際は現在の対象を確かめてからウィンドウの操作を行う。

## F3 · Rust版で使う境界

`web/src/notifications.ts` の `NotificationScreen.select` は異なるworkspace・管理接続を選ぶと同期的にloadingを公開し、二つの既存購読を使う。 `publish` は両方の初回を受け取るまでreadyを出さない。 `receive` はwatch_id、workspace、revisionを照合する。 `waiting` は共有の先送りと対応済みを除いた現在の待機。配信はこの既存公開を購読し、最初のreadyを基準とする。 `WorkspaceSession.vue` に現在の `terminalVisible` と既存の `openNotificationPane` があり、画面の判断や選択経路を再利用できる。バックエンドへの追加リクエストを常時送る必要はない。

## F4 · 確認できる観測

既存の通知画面試験と `scripts/machine_question_fixture.py` は、隔離した実PTYから報告し、別々のブラウザー画面と実OpenSSH先のA/Bに状態を固定できる。ChromiumのOS通知APIは、許可済みコンテキストと実コンストラクターを呼ぶ観測を組み合わせる。ブラウザーでの生成・閉鎖・クリック配送の確認と、各OSの実際の通知領域の見え方は別の観測になる。非対応環境と拒否後の状態は分岐を持つ既存のブラウザー向け手順を参照する。
