# レビューガイド: 契約と基準入力

## 概要
差分の大部分はgenerated ledger/golden。Rust製品コードは無変更。W0の追跡対象と基準を固定し、未取得のservice意味やformal性能の成功を創作しない。

## フローと注意点
- tools/compat/capture.mjs: 原本HEAD/clean確認→75protocol module隔離型消去→285runtime/AST key一致→1140合成params golden。
- entries.mjs/check.py: 全578入口の未知列はnull/unmapped。既知5証跡だけ、そのhash/row/fixtureと1対1で対応する限定verified。
- output.mjs: 原典内へのmkdirも防ぎ、生成後の置換/復元が共に失敗したら旧backupを残す。
- tools/perf: 正式60秒/180秒条件と1MiB corpus、PID identity/単位を確認するLinux collector。record validationは対象role・sampling・負荷・drainを検査し、formal予算合格を返さない。
- .gitattributes: raw golden/測定データ/hash参照するreportのbyte/改行を保つ。raw TAPの空白を削って証拠を書き換えない。

## 検証と限界
36tool testsと隔離6smokes。Rustは直前の48tests/clippy/buildからsource無変更。修正のnegative control rawはtest-result.md。
WSのresponse/auth/events、動的path/委譲command等、全OS/正式性能/製品server移行は未完了。docs/migration/progress.mdと親T1/T2だけ準備/独立codecの受入へ更新し、他の段階は未完了に保つ。
