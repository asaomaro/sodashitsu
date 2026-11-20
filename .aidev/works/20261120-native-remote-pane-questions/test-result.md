# 検証記録

## T1 · 接続先の質問登録

- `cargo test --offline --locked -p sodashitsu-server --lib pane_question` は16件成功。実bridgeのTerminalClientと実ペインソケットを使い、質問一覧・本文、別runと重複の拒否、最初の回答、物理切断直後の `no_screen` を検証した。ローカルの取消・期限・再接続も同じ実装で通過した。
- 別worktreeで一覧のrun保持だけを外すと `question list reached transport without its pane gate`、物理peerの保持だけを外すと `the physical peer could close before question transport acceptance` で失敗した。元の実装では同じ検証が成功した。
- 認証の接続観測をゲート経由に戻した負対照は `bridge authentication waited for the question peer gate: Timeout` で失敗した。復元後は接続認証と同期受付を同時に進められた。bridge全体の試験も81件成功した。
- 実WebSocketを使った検証中、バッファ0の `start_send` がbridgeの物理I/Oを直ちに呼び出し、保持中の認証へ再入した。bridge側では有界のフレームを同期受付し、資格の保持を解いてから既存I/Oをflushする。ローカル側のバッファ設定は従来どおり。

## T2 · AのWebSocket中継

- 実A/BのサーバーとUnix bridgeで、2欄各5,000文字の回答をBの元runの質問へ返した。49,409バイトをAの公開WSとBの私有WSで拒否した。各欄の文字数が上限内でも回答オブジェクトが49,153バイトならBが拒否し、その質問を引き続き回答できた。16,385バイトの端末入力と状態取得はAで拒否し、SSHの物理送信の入口に入らないことを観測した。通常のWS制御フレームとアプリケーションpingも通過した。
- 往路で既存の予備確認直後にscopeを失効させ、その後にUnixの実書込みへ入るDataを観測した。復路は同じ失効をブラウザーの同期受付直前に行い、フォームが届かないことを確認した。現在のscopeから同じ保留に有効な回答を1回返した。
- 別worktreeで往路の保持を外すと `a stale answer reached the physical bridge writer`、復路の保持を外すと `unexpected frame` と実フォーム受信、Aの操作別上限を外すと `pane_input entered the SSH write path`、Bの既存回答上限を外すと `invalid_request` の代わりに成功したことで各検証が失敗した。読み取り側だけ書込み期限を外すと `browser.read(&mut input).await` の期限後拒否が失敗した。復元後、接続先ランタイムは169件成功、実行バイナリを別途必要とする既存試験6件は対象外だった。
- Vueの接続先スコープの型も同時に更新した。現行の接続先を開けることを保ち、パーサーとスコープの既存18件およびVueの配布ビルドを確認した。

## T3 · 現在の質問画面

- Vue全体535件と配布ビルドが通過した。ローカルと接続先で同じフォームを受信して回答でき、質問機能のない接続では購読が行われない。物理bindingの更新前にキューへ入った確定通知を無効にし、旧ソケットの更新通知と回答は新しい画面へ持ち越さない。
- 別worktreeでbindingの確認だけを外すと、保留中に接続を替えた回答のPromiseが成功に変わり、回帰試験が失敗した。変更を戻し、ソースのバイト列が一致することを確認した。
