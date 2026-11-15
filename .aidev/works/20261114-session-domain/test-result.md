# 検証記録: session domain

## T2
328case（97受理231拒否）の受理/成功値比較とroundtrip、予算、重複key/binary64、不正JSON/秘密非漏洩を検証。明示JSON境界差2件は原典では受理するがRustはInvalidJson、sourceOutputJsonをoracleへ保持する。
初回比較はproject-utf16-limitで失敗し、rootがZod4.6.5のcodepoint長を一次確認して補正。r2は4test成功、clippyはtestのformat入れ子を指摘しformat_argsへ補正。r3は328caseと4test成功/clippy成功。最終5testはt2-tests-final.txtへ。全体/外部smokeは後工程。

## 未検証の穴
純粋documentだけでIO/復元/mutation/認証/transportは後続。予算と2JSON境界差は明示し、親T6の全互換受入を今回で宣言しない。

T2 R1はUUID説明のshould1（実装は原典通り）を記録後、通常UUID/max特殊値の区別を補正しuppercase-max拒否を追加。329case/97受理232拒否と5testsがt2-tests-recheck.txtで成功。既知JSON境界差2件も原典結果を捕捉して固定検査。

## workspace検証
workspace fmt/check、clippy allfeatures/alltargets -D warnings、allfeatures test成功。279passed/0failed/0ignored、54suites（compile-fail docs2含む）。不変のPTY default-only unsupported1は直前workで検証済み、unique280。default check成功、release allfeatures/alltargets成功（1m21s）。float_roundtripは既存serde_json版のfeatureのみ、Cargo.lock差は新local domain package7行だけでregistry依存版/ checksumは不変。
