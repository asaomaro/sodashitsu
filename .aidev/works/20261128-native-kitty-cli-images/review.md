# レビュー記録

## タスク点検ログ

- T2 / ラウンド1 / Terra medium / `CHECK: ok`, `FINDINGS: 0`。対象は専用窓の画像購読、固定runの検査、既存実窓スモークのparams。ソースの独立点検のみで全体の受け入れを代替しない。

- T1 / ラウンド1 / Terra medium / `CHECK: ok`, `FINDINGS: 0`。対象はVTE/ANSI、Kitty保留とPNG符号化、LiveSession/ownerとテスト。独立点検時点ではコンパイル中のため、実行結果は別途確認する。同期rawの所有と期限起点はD4、無出力のowner回収は読取専用probeで区別する。

- T1 / ラウンド2 / Terra medium / `CHECK: ok`, `FINDINGS: 0`。R1後に実採取で発見したD5の本文decoder設定と小unit、owner試験assertの整形だけを再点検。標準文字集合・正確padding・寸法と予算を保ち、既存OSC 1337の復号を変えないことを確認。実行での発見はtaskcheckの指摘件数へ混ぜない。

- cross / ラウンド1 / 新しいTerra mediumコンテキスト / `CHECK: ok`, `FINDINGS: 0`。全3タスクのVTE/Term/owner、既存wire、通常/固定窓の所有とT3実CLI・実画面の接続を点検。外部資料はrootの一次照合を参照し、点検者は再照合しない。

- test差し戻し: 外部a60caf3bの実CLI smokeで新spec29行のbbox一時nullを観測。実画面の失敗をtest-resultに修正前転記し、現在の画像要素をpollするテスト修正へ。製品/資産/候補binaryは不変。

- cross / ラウンド2 / Terra medium / `CHECK: ok`, `FINDINGS: 0`。外部smokeのbbox null後の新テストhelperと同類の矩形取得を再点検。現在要素のnon-null/非ゼロをpollし、画像の色/位置/入力先の検査を弱めていない。製品source/配布候補不変。
