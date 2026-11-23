# タスク · Vueの現在の画面に回数上限を表示する

- [x] T1。厳格な通知の解析、通常Clientの選択式購読、世代・接続と登録ID、期限切れ・不正・欠落の処理を作る。上限を提供しないRustサーバーは通常の利用不可を返す。監視Clientのreadyが先のケースと有効化が先のケースを分け、各物理接続への初回要求が一度であることを確かめる。通常の入力・構成取得、登録中の期限切れ、旧応答と旧通常ソケット、別機器の要求なし、有効な通知、形・サイズ・件数の拒否を確かめる。独立点検対象。
      対象 `web/src/{graph-limit-notice,client}.ts`、 `web/tests/client.test.ts`、 `crates/server/src/runtime/ws.rs`。 [既存のClientとwire](research.md#a2-現在の通常管理接続と資格)。 `pnpm --dir web exec vitest run tests/client.test.ts`、 `pnpm --dir web typecheck`、 `cargo check --locked -p sodashitsu-server --lib`。
      依存: なし
      AC: AC1, AC2, AC3
- [x] T2。現在の画面が所有する既存ClientとAppの通知モデルを結線する。Appで採用から4秒の最大3件、古い接続による誤消去の防止、グラフ開閉と消灯時刻の保持を実装する。通常画面とLocalGraph内に同じ読み上げ部品を使う。時計を使った4件の順序、消灯と接続世代の試験を作る。接続の所有は独立点検対象。
      対象 `web/src/App.vue`、 `web/src/graph-limit-notice.ts`、 `web/src/components/{WorkspaceSession,LocalGraph,GraphLimitNotices}.vue`、 `web/tests/graph-limit-notice.test.ts`。 [固定TypeScriptの表示](research.md#a1-固定typescriptの通知)。 `pnpm --dir web exec vitest run tests/graph-limit-notice.test.ts` と `pnpm --dir web typecheck`。
      依存: T1
      AC: AC1, AC2, AC3
- [x] T3。固定の実バイナリと組込みVueで、二つのChromiumで、片方は通常画面でグラフを閉じ、片方はモーダルのグラフを開く。実PTYが同じ配送の本文とEnterを受け、両画面に同じ線と上限1回が一件ずつ表示されることを確かめる。グラフ開閉の読み上げ先、元の消灯、フォーカス、既存の入力を確認する。実OpenSSHの表示でも通常監視から現在の通知を受け取り、別機器WSに購読を送らず、旧表示を抑止することを確認する。
      対象 `web/tests/{graph-links,graph-local,machine-workspace}.spec.ts` 、空の通知と既存状態の読み上げを区別する `web/src/components/GraphLimitNotices.vue` の修正、再生成した `web/dist/assets/app.{css,js}`。 [実画面の入口](research.md#a3-実画面の試験入口)。 `pnpm --dir web build`、`pnpm --dir web test`、`SODA_SERVER_BIN=/absolute/path/to/soda pnpm --dir web exec playwright test tests/graph-links.spec.ts tests/graph-local.spec.ts` と `SODA_SERVER_BIN=/absolute/path/to/soda pnpm --dir web exec playwright test --config playwright.machine.config.ts tests/machine-workspace.spec.ts` と外部作業ツリーの `aidev smoke`。graph-localは従来のグラフ開閉とフォーカスを再確認する。期限切れで通常接続が途切れる変更と、旧接続の消去が新しい表示に届く変更を試験で検出する。
      依存: T1, T2
      AC: AC1, AC2, AC3
