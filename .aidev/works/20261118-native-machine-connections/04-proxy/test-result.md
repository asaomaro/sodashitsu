# テスト結果: 別マシンの公開API・転送・CLI（実装中）

## T1 管理一覧、変更、receipt、scope
- Rust 関連115件と実HTTP2件が成功。所有者の違い・旧boot・strict object/重複・Host/Origin・世代・保存不整合・既知receiptの再観測を確認。最初の表示検査のキー件数は試験自身の数え誤りで、期待するキーを列挙して修正した。
- 実 OpenSSH と Rust サーバ2台で公開 GET machines の current boot/peer/応答時刻、実 scope 発行、同じ利用者の再利用、別利用者の分離、未ログインと旧世代の拒否を確認。既存の恒久 `--machine-ssh` に組み込んだ。
- 5件の負対照をコンパイル成功・指定FAILED・元のbytes/SHA復元で確認。生ログは `negative/t1/`。production check warnings=0、整形/差分/スクリプト構文検査が通過。
- HTTP/WS転送、metadata、CLI、正式外部target smoke は後続の工程に残る。
