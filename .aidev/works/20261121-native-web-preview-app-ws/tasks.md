# タスク · 許可済みWebプレビューのアプリWebSocket

- [x] T1 · アプリWebSocketの開始・書込み・読取り・取消の型を定義する。
      対象 `crates/protocol/src/web_preview`
      依存: なし
      AC: AC1, AC2
      HTTPと同じパス・ヘッダー・正規UUIDを使う。候補が8/9件、重複・非トークン、空・最大256KiB・1バイト超、テキストの不正UTF-8と最大メッセージの制御エンベロープを独立点検する。
- [x] T2 · 現行の表示からアプリを開き、同じストリーム枠・物理認可で管理する。
      対象 `runtime/panes/preview/preparations`、`runtime/preview_http`、新しいアプリWS処理
      依存: T1
      AC: AC1, AC2, AC3
      上流の選択したプロトコルとヘッダー、テキストとバイナリー、無制限の空メッセージの抑制、HTTPを混在させた64/65件・24/25件の枠、取消と再利用、無操作の直前・等号、失効と実ソケットの閉鎖を独立点検する。提示外の応答はIDを返さず、要求取消を実送出フラッシュ前で競合させた場合は成功を返さない。どちらも実ソケットが閉じてから共有枠を再利用する。
- [x] T3 · 通常WSとBの中継へ結線し、アプリの本文を保護して送る。
      対象 `runtime/ws.rs`、`runtime/ws/preview.rs`、`runtime/machines/proxy/websocket.rs`
      依存: T1, T2
      AC: AC1, AC2, AC3
      最大の書き込み・応答が両方の経路を通ることと、他メソッドの上限・保留中の出力の認証を独立点検する。候補世代、表示、ヘルパーを個別に失効させ、旧出力と旧ソケットを回収し他操作が継続することを確認する。制御WSの同じ有効秒でHTTPとアプリWSの読取り・書込みを混在させ、合計64件が通り、65件目のみ対応するIDに `capacity` を返す。その後も同じ回線の既存ストリームと他操作が使えることを観測する。
- [ ] T4 · 配布構成の実アプリ、実PTY、実OpenSSHで検証する。
      対象 `scripts/smoke --preview-app-ws` と隔離フィクスチャ
      依存: T2, T3
      AC: AC1, AC2, AC3
      PTY登録のアプリで `/hmr?fixture=1`、`X-Preview-Test: fixture`、提示 `first`・`selected` と選択 `selected` を照合する。最大メッセージと `preview 日本語`・ `00 FF 01` の往復を観測する。Bの準備・開始で記録した依頼IDとストリームIDを控える。WebSocketのデータ応答を最初の物理書込み直前で止めて実SSHを切る。旧データの未着、新scopeの旧依頼IDによる `preview_ws_begin` と旧ストリームIDによる `preview_ws_read` の拒否、新Bの実メッセージ往復、受理前から使った同一Aアプリストリームと切断前後の同一A端末の別出力を確かめる。横断点検に含める。
