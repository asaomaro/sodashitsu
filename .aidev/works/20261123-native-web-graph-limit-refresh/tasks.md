# タスク · 自動停止を開いているグラフの設定に反映する

- [x] T1。LocalGraphで通知番号の増加を監視し、初回・手動・履歴購読の欠落復旧による設定読取りや管理欄の操作を待って、既存通常接続で確定設定を取得する。進行中と追加の保留を一つずつに制限し、同じ改訂の採用、設定処理の割込み、閉鎖・再表示、失敗時の従来設定を扱う。GraphLinksPanelの確定スナップショットだけを反映し、既存の下書き、編集基準、フォーカス、操作の結果を維持する。並行する通常操作と画面の世代は独立点検対象。
      対象 `web/src/components/{LocalGraph,GraphLinksPanel}.vue`。[設定の所有と取得](research.md#a2-現行vueの表示と設定の所有)。`pnpm --dir web typecheck`。
      依存: なし
      AC: AC1, AC2
- [ ] T2。配布Vueで通常接続の応答を保留し、初回読取り・保存・履歴購読の欠落復旧が先の三通り（先行処理の終了まで待ち、終了後の取得一回）、自動読取りが先の保存、通知の集約、閉鎖と再表示および通常接続の切替後の同じ改訂の旧応答、失敗と既存の手動更新をChromiumで観測する。実Linux PTYの上限1配送では本文とEnter、同じ改訂の停止属性と管理欄の再開、編集値・フォーカス・明示再開を確認する。閉じている他画面に読取りを送らず、開くと通常の初回取得を一回行うことも確認する。設定の旧応答か保留を誤ったときに関連試験が失敗することを確かめ、Vueを再生成する。
      対象 `web/tests/{graph-links,graph-local}.spec.ts` と `web/dist/assets/app.{css,js}`。[既存の実画面試験](research.md#a3-確認する画面と操作)。`pnpm --dir web build`、`pnpm --dir web test`、`SODA_SERVER_BIN=/absolute/path/to/soda pnpm --dir web exec playwright test tests/graph-links.spec.ts tests/graph-local.spec.ts` （graph-localでは既存の開閉とフォーカスも確認） と外部作業ツリーの `aidev smoke`。
      依存: T1
      AC: AC1, AC2, AC3
