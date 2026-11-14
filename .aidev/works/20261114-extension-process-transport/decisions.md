# 判断の記録

- D1: 全体W2aからprocess transportを独立workにする。元のhost controller全体の互換/承認/配布が完成したとは扱わない。
- D2: 基点223ac5c、feature/extension-process-transport。既存の未マージbranchをmainへ自動mergeせず積む。remoteはない。
- D3: 最初のbackendをLinux/WSL2に限定。Windows/macOSの最終対応要件は維持し、安全なgroup終了が未実装のOSで起動を拒否する。機能を廃止する判断ではない。

- D4: design独立点検should1件（環境加工の根拠パス）を修正。新規process状態/IO task/所有権境界があるためarchitecture工程を実施する。
- D5: Tokio1.54.1/nix0.31.3を固定する。processをoptional featureにし、既存codec/診断だけの利用にprocess runtimeを要求しない。

- D6: IO joinの片方が先に完了すると、timeout後の再joinで二重pollする不具合を修正。negative-control.txtに旧finishでの実失敗を保存し、元のbytesへ復元後passを確認した。
- D7: Tokio kill_on_dropは有効にしない。所有喪失(ECHILD)後にTokio自身が古いpidをkillしないよう、終了シグナルはGroupGuardへ一元化する。guardはchildより先にdropし、合図前もWNOWAITで所有を確認する。

- D8: T2独立点検should1件。全stdioが正常EOFになった後もleaderが後処理を続けられるよう、fault channelのNoneはerrorにしない。実process回帰テストで旧コード失敗を確認して修正した。

- D9: test-support featureでnative fixture binaryとrelease smoke exampleを有効化する。formal checksはall-featuresを必須にして無効featureを検証済みにしない。Node fixtureは開発側が絶対パスを解決し、Rust child実行へNode依存を増やさない。
- D10: T4の実チェックと最終reviewはtest/review工程で消化。T4チェックはscript/docs作成を示す。

- D11: crossは2ラウンドで終了。残った文書表現1件を最小修正し、最終独立reviewへ渡す。byte permit待ちのreceiver閉鎖は追加回帰testで修正前timeout/修正後passを確認した。

- D12: 最終独立reviewは0件。原典3ファイルのhash不変と参照repoのclean tracked状態を確認。既定sodactlのnormal依存treeにTokioが含まれないことも確認した。
- D13: autonomous指示に従い今回作成した成果物をstageし、feature/extension-process-transportへcommit。人間レビュー未実施、remoteなしのためPR/公開/mergeは行わない。
