# 調査 · 上限到達の購読と画面の所有

## 調査の問い

固定TypeScriptの通知の発生・件数・寿命・表示場所、現在のVueが持つ通常管理接続、Linux以外での呼出し、現在の実ブラウザーと実PTYの試験入口を調べた。

## A1 固定TypeScriptの通知

固定 `176b20258b2082fa92b70abebc07e08e3023caef` の `packages/web/src/store/graph.ts::notifyLimited` は、線を上限で止めたとき画面全体のtoastを使う。通知には線の題と回数を記す。 `packages/web/src/store/view.ts::toast` は短時間表示を最新3件に保ち、古いものから順に並べる。 `packages/web/src/components/Toast.vue` の短時間表示は4000ms。トースト一覧は `role=status` と `aria-live=polite` を使い、フォーカスを移さない。 `packages/web/src/App.vue:136` はモーダルのグラフや質問を開いているとき、その内側に通知を置く。モーダル外の要素はtop layerの下に隠れる。

現行Vueにも、`web/src/components/NotificationToasts.vue` の待機通知や `WorkspaceSession.vue` の接続状態・操作エラーがある。待機通知には利用者が操作するボタンと独立した有効期間がある。回数上限の知らせは短い読み上げ領域とし、追加操作やフォーカス移動のない固定TypeScriptの形が合う。グラフは `web/src/components/LocalGraph.vue::onMounted` が `showModal()` を使うため、同じ表示モデルをグラフ内へ渡す経路が必要。

## A2 現在の通常管理接続と資格

- 固定Rust作業 [管理配信](../20261123-native-local-graph-limit-events/design.md) の wire は `graph_limit_watch`・`graph_limit_unwatch` とイベント `graph_limit_reached`（登録ID、線UUID、上限回数）、`graph_limit_gap`（登録ID）。欠落まで同じ登録を使い、初期登録は過去の到達を返さない。グラフ履歴とは別の登録。
- `web/src/client.ts` の `receive` がwelcomeの現在UUIDを保持し、通常時は `state_read` の後でreadyを知らせる。 `clear` はepochを進め、旧ソケットのコールバック・受け付けた要求・画面購読を破棄する。 `watchGraphRuns` は現在の接続と登録ID、欠落後の再登録を扱う既存例。 `Environment.binding` は別機器への端末接続。
- `web/src/components/WorkspaceSession.vue` はローカルの画面で通常の `Client` を持つ。 `web/src/App.vue::startMonitor` は別機器への切替時だけローカル監視用の既存の普通の `Client` を開始し、 `returnLocal` がその監視接続を終了する。機器選択ダイアログ中の主接続は元のまま。
- `crates/server/src/runtime/ws.rs::Method` では上限手段がLinuxのみの列挙。固定welcomeには機能一覧が無く、未定義の方法を受信ループへ送ると要求の解析に失敗する。一方、同じファイルの通常の処理はLinux以外で通知購読などの既知の方法に `unavailable` を返す。上限も既知の方法にし、その分岐で対応できる。検証環境にはLinux Rust targetがある。

## A3 実画面の試験入口

- `web/tests/graph-links.spec.ts::codexGraphTerminals` で隔離したPythonをCodex名で起動し、実PTYの画面と入力を制御する。既存の二ブラウザーの配送ケースが、上限付きの線、行・フォーカス、実PTY終了文字を観測できる。同ファイルと `web/tests/harness.ts::frames` が物理管理WSの要求・応答を記録する。 `routeWebSocket` を使う既存の応答保留fixtureがある。
- `web/tests/machine-workspace.spec.ts` と `scripts/machine_web_fixture.py` は実サーバー2台と隔離OpenSSH経路を用い、配布アセットを比較し、ブラウザーの通常／別機器WebSocketを分けて観測する。既存の通常socket routeに受け取った登録IDを使う限定イベントを渡して、表示中の所有、旧route、端末scoped WSへの要求有無を確認できる。
- `web/tests/client.test.ts` は偽の時計とWebSocketで現在の操作・状態、旧登録、欠落、要求の保留を観測できる。表示の最大件数と期限には、採用時刻をずらした試験を使える。

## 設計への申し送り

自動購読に使う接続は、画面が持つ既存のローカル通常接続を切替前後で選ぶ。解析は現在の登録と正規化された固定wireを照合する。表示の寿命はAppが持ち、グラフの開閉でタイマーを作り直さない。Linux以外の利用不可は通常応答として返し、他の機能を同じ接続で使い続けられるようにする。
