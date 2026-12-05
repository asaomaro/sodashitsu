# 受入範囲 — Webの別タブへのペイン移動

Linuxローカルの通常Webから既存の端末を既存/新規tabへ移す一連の操作を受け入れた。移動本体は既存Rust/TUIの所有・計画・保存処理を使い、通常HTTPへのroute登録とatomic screen read、Vueの選択/確認/結果照合を加えた。新たな移動ドメインや旧互換はない。

最終製品/fixture HEADfeba707d、candidate-v3 manifestと正式browser R3のkeyboard1件（confirm focus回帰）およびR2の影響外2件、Rust4/Web184/browser3の191 unique。focus修正前の実2failと修正後3pass、task/cross修正独立点検0を[test-result](test-result.md)と[review](review.md)に記録。

通常cookieとnormal管理WSの所有を使い、Apply後の不明では再送せず旧Afterを現在の接続で照合する。記録は同じページの同login、正常保存の配置はサーバ再起動後に残る。再起動後の旧プロセス再接続、ページ再読込み後の操作記録、遠隔machine・他OS・OS実機IME・ラベルdragは対象外。

親T13.03.other-controlsの残る同tab内配置や任意work binding管理の棚卸し/受入は未完了。このleafだけで固定段階をacceptedにせず、基準2026-11-29-v2、82.7%・45/67・142/225を維持する。

確認段階のfocusは最終R1のSHOULD1として記録し、同旧candidate-v2の実RED1件→最終候補の正式R3実GREEN1件で確認した。最終修正の独立再レビューはreview.mdを参照。
