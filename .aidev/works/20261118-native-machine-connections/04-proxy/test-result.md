# テスト結果: 別マシンの公開API・転送・CLI（実装中）

## T1 管理一覧、変更、receipt、scope
- Rust 関連115件と実HTTP2件が成功。所有者の違い・旧boot・strict object/重複・Host/Origin・世代・保存不整合・既知receiptの再観測を確認。最初の表示検査のキー件数は試験自身の数え誤りで、期待するキーを列挙して修正した。
- 実 OpenSSH と Rust サーバ2台で公開 GET machines の current boot/peer/応答時刻、実 scope 発行、同じ利用者の再利用、別利用者の分離、未ログインと旧世代の拒否を確認。既存の恒久 `--machine-ssh` に組み込んだ。
- 5件の負対照をコンパイル成功・指定FAILED・元のbytes/SHA復元で確認。生ログは `negative/t1/`。production check warnings=0、整形/差分/スクリプト構文検査が通過。
- HTTP/WS転送、metadata、CLI、正式外部target smoke は後続の工程に残る。

## T2 スコープ固定の HTTP 転送
- machine関連119 / HTTP 4 / bridge 56件が成功。実経路の送信前と送信後の切断、未送信DATAの破棄、他channelの生存、JSON・固定エラー・許可経路・転送ヘッダを確認。
- 実OpenSSH + Rust 2台で、両方に同じpane UUIDがあってもAのlocal状態とは異なるBのstateを取得でき、実Bでworkspace作成201、確認済み404を保持。別owner、再帰や不許可の経路、percent encodingを拒否。末尾のSSH dataで相手が先に正常終了する場合、fixtureは残留pipeを読み切り、実bridge exitを検証する。
- 7件のguardと、R2物理DATA境界の2件を個別に変え、コンパイル成功→指定FAILED→SHA/bytes復元。生ログは `negative/t2/`。production check/fmt/diff/smokeスクリプト構文を確認。
- R2修正後の実起動確認は `t2-ssh-http.log`。WS/summary/CLIと外部独立targetの正式検証は後続。

## T3 スコープ固定の native WebSocket
- 関連122件。握手の受信上限、未成立のブラウザupgradeの有界所有、実duplexで自動Pongの出力が止まった場合の期限を検証。3件のguardを個別に変え、コンパイル成功→指定FAILED→bytes/SHA復元。生ログは `negative/t3/`。
- 実OpenSSH + Rust 2台で、soda.v1・welcome・state read・実pane subscribe/ACK・入力後の端末表示・resize・Ping/Pongと通常Closeを確認。Aの接続ID、別B realmの実接続ID、古いrun、別のlocal caller、不正subprotocolを拒否。ログアウト後も別のlocal callerのBソケットが動作し、Bの実PTYは維持された。
- 生ログは `t3-ssh-native-ws.log`。production check/fmt/diff/スクリプト構文を確認。summary/CLI・Vueと正式外部targetの受入は後続。

## T4 共有概要と通常 WebSocket の購読
- machine 127、HTTP 4、WS 3、bridge 56 の計190件が成功。概要parse、購読のcoalesce、実保存/manager更新、通知前の実mux切断、summaryだけの期限前更新を検証。
- 4件の制限をそれぞれ変更し、コンパイル成功→指定FAILED→bytes/SHA復元を確認。生ログと復元SHAは `negative/t4/`。
- 実OpenSSH + Rust 2台で、無購読時の概要IOなし、同じBの概要を2購読者で共有、Bのworkspace追加の配信、最後の解除後の実B RealmClosedとチャネル終了、再購読時の異なるチャネル、B privateでの再帰拒否を確認。生ログは `t4-ssh-metadata.log`。実別UIDのprocess試験と正式外部worktreeは後続。

## T5 sodactlの管理と接続先の読み取り
- CLI回帰52件とプロセス境界14件が成功。3件の独立負対照でbuild成功・該当ケース失敗・元bytes/SHA復元を確認した。
- 実OpenSSH + Rust 2台でlist/add/replace/rename/enable/disable/remove/reconnect/statusと終了済みcancelの拒否を確認。mockで有効なcancelの受付と同一IDを確認。実A/Bに同じpane UUIDがある状態で、既存local stateと対象Bのstate、pane info/statusを区別した。
- listのrevisionが進んだ後も、元の3値で同一操作のreceiptを取得できた。不正応答では変更後の結果を不明として元IDを返し、再送しない。生ログは `t5-*.log` と `negative/t5/`。

## T6 結合試験の入口と手順
- `./scripts/smoke --machine-ssh` にrelease CLIの境界試験と実B読み取り・管理操作を追加した。aidevの既存の登録項目が新しいCLIを実行するため、同じコマンドを設定に重複登録しない。
- シェルとPythonの構文確認、T5の実サーバーとCLIの結合を確認済み。コミットしたrelease成果物を使う独立worktreeの正式検証はtest工程で実行する。

## 横断点検の修正
- 関連machine 130件、bridge 56件が成功。実Unix streamで先頭が0バイトのまま取消、先頭1バイトを観測後に取消、mux停止通知前の発行済みスコープとWS受付の拒否を確認。3件の負対照の生ログと復元SHAは `negative/cross/`。
