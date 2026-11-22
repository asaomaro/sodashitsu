# 調査 · VueでClaude Codeの通知の判断を共有する

## R1 · 固定TypeScriptの操作と反映

固定SHA `176b20258b2082fa92b70abebc07e08e3023caef` の `packages/web/src/notify/NotificationController.ts:71–83` はマシンscopeをまたぐ古い操作返信を捨て、同じ通知を対応済みにした結果を保持する。 `:240–253` は判定済みを二度見せず、先送りは履歴へ移す。 `:353–369` は対応・先送りで共有操作を送る。`components/NotificationBell.vue` と `NotificationHistoryDialog.vue` が待ちの一覧と対象ペインの導線を持つ。固定版の通知音やOS通知の経路は次の独立作業。

## R2 · Rustの現行プロトコルとVue接続

`crates/protocol/src/notifications.rs:20–118` は選択中の現行workspace/pane/runを対象とし、現在の通知の取得、共有設定の読取り・購読・更新を分ける。サーバーの更新完了はリビジョンと確定した一件を返し、全体更新はリビジョンと最大512件のsnapshotを配る（`:162–238`）。操作できる種別は現在のClaude Code入力待ち。Rustの通知IDと対象の三組、サーバーで確定したrevisionを既存のTS側の判定規則に割り当てる。受信は安全整数の桁を超えるrevisionを扱う既存の10進文字列規則を使う。

`crates/server/src/runtime/ws/notifications.rs:59–115` は同じ接続で一件まで現在取得・判断更新を保持する。UIは実画面内の問い合わせを直列化し、通信中・失効・対応済みを既存の切断管理から観測する。 `web/src/client.ts` の通常管理WSに応答検証とイベント振分け、 `web/src/workspace.ts` と `App.vue` の現在ワークスペース／機器切替に接続する。別機器の通知機能が既存のscopeと保存を使うことは、この段階で実装と試験の範囲を決める。別経路を開かない。

## R3 · 実操作の検証

`crates/server/src/runtime/panes/tests/notification_ws.rs` と `scripts/smoke_notification_state.py` が使う独立テストの実PTY・認定報告を再利用する。2つのChromium画面が現在の通知を受ける時点はDOMで観測し、先送り、履歴からペインへ、対応済み、同じサーバーへの再接続を順に実行する。別ワークスペースで元の表示が消え、元へ戻ったときは状態が再取得されること、通信エラーと取り違えないことを観測する。

### 現在の通知と決定の違い

現行 `notification_changed` は共有済みの判断だけを差し替える。新しい待機を追加する `runtime/panes/hub.rs:940–977` からは、判断状態を変えるイベントは出ない。選択中のワークスペースの待機を反映するには、このHubの認定済み待機の変更を通知する細い経路が要る。Vueの端末出力を解析したり、全ペインを定期ポーリングしたりすると認定と寿命が分かれ、Rust化で求める軽さも失う。
