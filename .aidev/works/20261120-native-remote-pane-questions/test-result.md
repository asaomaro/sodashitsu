# 検証記録

## T1 · 接続先の質問登録

- `cargo test --offline --locked -p sodashitsu-server --lib pane_question` は16件成功。実bridgeのTerminalClientと実ペインソケットを使い、質問一覧・本文、別runと重複の拒否、最初の回答、物理切断直後の `no_screen` を検証した。ローカルの取消・期限・再接続も同じ実装で通過した。
- 別worktreeで一覧のrun保持だけを外すと `question list reached transport without its pane gate`、物理peerの保持だけを外すと `the physical peer could close before question transport acceptance` で失敗した。元の実装では同じ検証が成功した。
- 認証の接続観測をゲート経由に戻した負対照は `bridge authentication waited for the question peer gate: Timeout` で失敗した。復元後は接続認証と同期受付を同時に進められた。bridge全体の試験も81件成功した。
- 実WebSocketを使った検証中、バッファ0の `start_send` がbridgeの物理I/Oを直ちに呼び出し、保持中の認証へ再入した。bridge側では有界のフレームを同期受付し、資格の保持を解いてから既存I/Oをflushする。ローカル側のバッファ設定は従来どおり。
