# テスト結果 · ブラウザーPCのプレビューゲートウェイ

## 受け入れ基準

- AC1 · 実ポートの受付は `127.0.0.1`。ランダムな `p<32桁>.localhost` にだけ応答した。実Chromiumがnonce付きページを取得し、フラグメントを消した状態で正しいOriginの認可POSTを送り、204を得た。アプリのDOMが見えるまで待ち、管理WSから受理した。ChromiumのCookieは管理用 `soda_rust_session` とローカル用 `__Host-soda-preview` が別ホストにあり、HTTPOnly、Secure、Path=/、SameSite=Noneを確認した。
- AC2 · 実TCPで別Host、重複Host・Origin・Cookie、予約経路、別Content-Type、2,048/2,049バイト、並行する同一チケットの成功1件と再利用の拒否を確認した。Chromiumから得た正しいCookieを使う別OriginのPOSTとWSはBの実ゲートウェイで403となり、上流に到達しなかった。応答や診断に資格値が含まれないことを確認した。
- AC3 · 制御時計でチケットとCookieの期限直前・等号を確認した。実認可POSTの本文途中、Cookieの最初の物理書込み直前、アップグレード後の接続をそれぞれ閉鎖した。閉鎖した待受からCookieが届かず、別待受は認可を続けた。ロック前の時刻取得と取消後の書込みについて負の対照を取った。
- AC4 · 実PTYのCLIでAとBの候補を登録し、通常の手動ヘルパーで表示した。Chromiumから `POST /echo?fixture=1` に `native preview` を送って同じ値を受け、別のSSEでは終端前の `data: first` と後続を受けた。アプリWSの `preview 日本語` と `00 FF 01` が同じ種別で往復した。上流で `Cookie: session=fixture`、`X-Preview-Test: fixture`、上流自身のHostを照合した。Chromeが受けた応答でCookieのDomain除去、偽造ゲートウェイCookieの除外、`X-Preview-Response: fixture` の保持を確認した。
- AC5 · 共有データ64回/秒と既存制御20回/秒を実制御フレームで確認した。確定した容量拒否だけを再試行し、結果不明の書込みは再送しない。Bの表示を撤回して同じ上流を個別に追跡した23本のBソケットと古い待受が閉じ、同じヘルパーの別表示B2は応答を続けた。B2で5本のアプリWSとSSEを動かした状態から実OpenSSHを切断し、該当ゲートウェイと各アプリWSの終端を確認した。Aは同じブラウザーのアプリWSと同じ管理WS、ペイン・runの端末出力を両方の切断前後で維持した。シグナルによる手動ヘルパー停止と、無通信の表示を500msごとに確認する経路も検証した。

## 試験の構成

Playwrightで作った仮の親応答は、Chromiumがループバックと分類せず `ERR_BLOCKED_BY_LOCAL_NETWORK_ACCESS_CHECKS` で拒否した。実HTTPの管理Originを利用し、iframeの許可先を現在のループバックOriginに限定して動作を確認した。Vueの表示導線は後続で検証する。

開発版の試行では、共用テスト用サーバーが別用途の事前処理を待ち、停止がタイムアウトした。A・Bをともに製品の `soda serve` で起動して解消した。Chromiumで負荷を掛ける間の端末ACKも専任の観測スレッドで返すようにした。

認可の時刻と物理送出、HTTP開始期限、WSのClose、監視時刻、時計差、取消の予約と制御上限の負の対照は[独立点検ログ](review.md)に記録した。

## 配布構成

配布用コミット `300b4a5c` の別作業ツリーを固定した。Chromium 153.0.8010.12、システムOpenSSH 9.6p1と、実際の `soda`・`sodactl` を使用した。Rust 171件（プロトコル21、CLI85、プレビュー60、機器WS8件中プレビューとの重複3件）、Vue 80件、ブラウザーと実SSHの統合1件の計252件が通過。起動確認5コマンドと作業ツリーの整合も通過した。

```text
HEAD is now at 300b4a5c fix(preview): preserve other displays during cancellation bursts
test result: ok. 21 passed; 0 failed; 0 ignored; 0 measured; 81 filtered out; finished in 0.00s
test result: ok. 85 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 3.53s
test result: ok. 60 passed; 0 failed; 1 ignored; 0 measured; 1015 filtered out; finished in 3.88s
preview gateway smoke: Chromium authorization, POST, SSE, app WS, 23 B sockets revoked with B2 live, physical OpenSSH cut preserves A
test result: ok. 8 passed; 0 failed; 0 ignored; 0 measured; 1068 filtered out; finished in 0.43s
      Tests  80 passed (80)
smoke: pass (exit 0, 5 本)
```

最終レビュー後の修正コミット `0bb94f23` を同じ別作業ツリーへ固定し、配布用の起動確認を再実行した。Rust 172件、Vue 80件、ブラウザーと実SSHの統合1件の計253件が成功した。開始と取消が重なっても別ストリームのデータが先に進み、通常HTTPの書込みを止めた実TCPは期限後に応答せず、アプリ枠が戻った。先行ヘッダーを受けたSSEは試験で短縮した通常期限を越えて続いた。

```text
HEAD is now at 0bb94f23 fix(preview): isolate application traffic and enforce physical HTTP deadlines
test result: ok. 21 passed; 0 failed; 0 ignored; 0 measured; 81 filtered out; finished in 0.00s
test result: ok. 86 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 3.57s
test result: ok. 60 passed; 0 failed; 1 ignored; 0 measured; 1015 filtered out; finished in 3.83s
preview gateway smoke: Chromium authorization, POST, SSE, app WS, 23 B sockets revoked with B2 live, physical OpenSSH cut preserves A
test result: ok. 8 passed; 0 failed; 0 ignored; 0 measured; 1068 filtered out; finished in 0.42s
      Tests  80 passed (80)
smoke: pass (exit 0, 5 本)
```
