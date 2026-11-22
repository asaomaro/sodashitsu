# 調査 · Rustの端末版で現在のペインを表示する

## F1 · 固定TypeScript版の端末の所有

参照は `/workspaces/sodashitsu-main-live-assistant-agents` の `176b20258b2082fa92b70abebc07e08e3023caef`。`packages/tui/src/app/processIo.ts` は入出力のtty、寸法と入力、SIGINT・SIGTERM・SIGHUPを分けて扱う。`packages/tui/src/app/terminalModes.ts` は代替画面を開き、通常終了・シグナル・例外で外側の状態を一回戻す。`packages/tui/src/term/PaneTerminal.ts` はペインのモデルを外側の画面から分け、サーバーの問い合わせ機能を二重に実行しない。本作業はこの所有・復元の境界を使う。現行Rustのサーバーが画面セルを投影しているため、クライアントで別のANSIエミュレーターを動かす根拠はない。

## F2 · 現行Rustの接続と照合

サーバーの `crates/server/src/runtime/ws.rs` に通常の `welcome`、`state_read`、`pane_subscribe` と `pane_ack` がある。`crates/server/src/runtime/http.rs::pane_status` は認証を確認して個別ペインのrunと状態を返す。subscribeはpaneとrunを照合し、表示側がACKを送るまで別の投影を同じ管理WSで送らない。`crates/sodactl/src/ws_client.rs` は通常の `soda.v1` アップグレードに既存の `accepted_upgrade` を使う。現在の `management-client::Socket` は順次RPC用で返信以外の通知を消費する場合がある。共通のアップグレード・境界は使い、投影イベントと応答の配送は専用経路で保持する。

## F3 · 投影と描画境界

現行 `web/src/protocol.ts::TerminalModel` はpane、run、base sequence、新しいsequenceを照合し、`terminal_begin`・`terminal_rows`・`terminal_commit` を一組として確定する。参照行を現在の確定済み集合と新規の行で解決し、不完全な行やIDが違う更新は確定しない。サーバーは1フレーム1MiB、1トランザクション16MiBを上限とする（`crates/server/src/runtime/ws.rs`）。`crates/terminal/src/render.rs` に画面色、カーソル、行のスタイルとUTF-8の長さ・セル幅がある。画面に書くデータと端末制御を分け、VT制御を入力文字として外側の端末に流さない。既存 `crates/server/tests/terminal_stream.rs` の実PTYを追加の外側PTYで開き、ブラウザーでの確認と独立に描画を観測できる。

## F4 · Linuxの復元と試験

既存の `crates/pty/src/linux/owned.rs` が `rustix::termios::tcgetwinsize` を使う。同じ固定依存に `tcgetattr`、`Termios::make_raw`、`tcsetattr` がある。起動前の属性を所有が始まる前に保存し、失敗時を含めて復元する。外側の実PTYの通常入力と寸法変更を試験する。対象側のPTYには入力とサイズを送らず、接続を閉じた後も別の接続が同じrunを使えることを試験する。行やANSIコードを書けたこととエミュレーターに見える画面が復元したことを分けて観測する。

外側エミュレーターのカーソル表示の照合には、ルールを固定した `third_party/vte/src/ansi.rs` のprivate mode 25と `third_party/alacritty_terminal/src/term/mod.rs` のprivate mode報告が使える。問い合わせ未対応の外側端末も扱うため、応答を得た場合にだけハードウェアカーソルの表示状態を変更する。

管理WSは受信で60秒の無通信期限を延長する。既存Vueの送信周期は20秒。閲覧中にサーバー発行の投影が来ない場合も、同じWSのPingで接続を保持できる（`crates/server/src/runtime/ws.rs` の受信ループ、`web/src/client.ts` のwelcome以降）。
