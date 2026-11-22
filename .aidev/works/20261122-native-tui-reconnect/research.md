# 調査 · Linux端末表示の再接続

## 調査の問い

旧版の再接続と状態表示、Rustの現在の端末選択、投影の確定と入力、切断試験の再利用点を調べる。

## 判明した事実

- 固定TypeScript `176b20258b2082fa92b70abebc07e08e3023caef` の `packages/client-core/src/net/Connection.ts::scheduleReconnect` は再接続中の表示を指示し、1秒から倍増して最大30秒まで待つ。 `packages/tui/src/net/TuiNet.ts::probeServer` は現行Cookieが通れば新しいセッションを作らない。Rustの `soda tui` は認証済みセッションを明示で受け取るため、再接続に同じ値を使用できる。
- 同TypeScriptの `packages/tui/src/render/chrome/tabBar.ts` と `packages/tui/src/modes/ConnectionsView.ts` は、端末とは別に再接続中を表示する。Rustの `crates/tui/src/screen.rs::paint` は通常時に最上段の見出しと端末本文を描く。現在の利用者側の終了操作はCtrl+B、続けてQ、またはシグナル。
- Rustの `crates/tui/src/view.rs::TerminalSession::connect` は現在の端末モードでシグナルと終了キーを処理しながら接続を開く。ペイン巡回から戻る経路の `Destination::PreviousRun` は `Endpoint::connect_in_tab` で元のタブとrunを固定する。
- `crates/tui/src/connection.rs::Reader` は現行stateからタブと対象を確認する。 `Viewer::view` はペイン切替後の初回投影を `pane_confirm` で照合してから描画し、描画後にACKを返す。描画前のキーは `Interactive::ready` の入力境界で破棄する。
- `Viewer::view` は未完了投影、保留入力応答、接続読取りを同じループで所有する。 `Viewer::drive` は退出時に実クリップボード処理を取り消して回収する。 `run` はすべての終了から共通の外側端末の復元へ進む。
- `scripts/smoke_terminal_viewer.py` と `scripts/smoke_terminal_input.py` は実PTYと管理WSを中継し、未確定の投影と応答待ちの入力を切断した場合に操作を再送しないことを検証している。既存のソケット中継は実投影の確定応答を保留できる。

## 実装アンカー

`crates/tui/src/view.rs::TerminalSession::drive` と `Viewer::view` が切断時の分岐。 `crates/tui/src/interactive.rs::Interactive::begin_switch` が入力の世代を交換するときの破棄。 `Connection::tab_scope` と `Reader` の現在のタブが対象を特定する。

## 設計への申し送り

同じ認証と同じ実行の確認、未確定の入力と投影の保護、外側端末を復元する既存処理を使う。管理接続中を知らせる表示も、通常の画面とは別に利用者が観測できるようにする。
