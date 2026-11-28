# レビュー記録

## タスク点検ログ

- T2 / ラウンド1 / Terra medium / `CHECK: ok`, `FINDINGS: 0`。対象は専用窓の画像購読、固定runの検査、既存実窓スモークのparams。ソースの独立点検のみで全体の受け入れを代替しない。

- T1 / ラウンド1 / Terra medium / `CHECK: ok`, `FINDINGS: 0`。対象はVTE/ANSI、Kitty保留とPNG符号化、LiveSession/ownerとテスト。独立点検時点ではコンパイル中のため、実行結果は別途確認する。同期rawの所有と期限起点はD4、無出力のowner回収は読取専用probeで区別する。

- T1 / ラウンド2 / Terra medium / `CHECK: ok`, `FINDINGS: 0`。R1後に実採取で発見したD5の本文decoder設定と小unit、owner試験assertの整形だけを再点検。標準文字集合・正確padding・寸法と予算を保ち、既存OSC 1337の復号を変えないことを確認。実行での発見はtaskcheckの指摘件数へ混ぜない。

- cross / ラウンド1 / 新しいTerra mediumコンテキスト / `CHECK: ok`, `FINDINGS: 0`。全3タスクのVTE/Term/owner、既存wire、通常/固定窓の所有とT3実CLI・実画面の接続を点検。外部資料はrootの一次照合を参照し、点検者は再照合しない。

- test差し戻し: 外部a60caf3bの実CLI smokeで新spec29行のbbox一時nullを観測。実画面の失敗をtest-resultに修正前転記し、現在の画像要素をpollするテスト修正へ。製品/資産/候補binaryは不変。

- cross / ラウンド2 / Terra medium / `CHECK: ok`, `FINDINGS: 0`。外部smokeのbbox null後の新テストhelperと同類の矩形取得を再点検。現在要素のnon-null/非ゼロをpollし、画像の色/位置/入力先の検査を弱めていない。製品source/配布候補不変。

## 主担当の要件・価値・一次照合

- 要件はcoverage 9/9、全3taskが対応しgap 0。test-resultのAC表と実物source/配布証跡を突き合わせた。実CLIを通常PTYから出して実画素と次入力を確かめ、人工APCとACKだけを正常利用の代用にしていない。
- 価値はローカル/選択SSH Webと固定run窓で同じ画像・文字を読み作業を続けること。既存のTerminalPane/画像投影/入力を再利用し、画像を別pane/runへ運ばず、承認UIや余分なfocus移動を導入しない。
- rootが公式Kitty reference/文書、固定TypeScript、実Chafa採取、固定png/base64依存、RFC 4648を直接照合した。D4/D5の違いと支持範囲はresearch/design/decisionsに記録。第三者の要約を一次資料扱いしない。
- 所有と資源は有界APC/転送/符号化/資産/配送を別に保持。通常の画像無し端末に専用task/active timerを増やさず、同期描画と入力readyの意味を分離。初回移行・旧形式推測や互換処理は追加していない。

## ラウンド1 · fresh final

新しいTerra mediumコンテキストが全work差分を独立reviewした。`REVIEW: ok`, `MUST: 0`, `SHOULD: 0`, `NIT: 0`。VTEからPTY owner、固定run窓と試験記録まで確認。外部一次/固定TypeScriptの再照合と実行/編集は行っていない。rootも上記の要件・価値・一次照合と実画面を確認した。

- fresh final後の検証/レビューガイドの文書再点検: `REVIEW: ok`, must/should/nitすべて0。件数・既存失敗・支持範囲・D4/D5・同候補の外部失敗と再確認・metadata欠落の開示に矛盾無し。実装と試験sourceは変更していない。
