# 要件: 旧JavaScript値正規化の撤去

## 背景 / 課題
利用者は初回移行・互換処理を全面不要と指定した。native JSONとRPC切替が完了し、旧ECMA値正規化の利用先がなくなった。charterなし。親native-sodashitsu T2の継続。

## 目的 / ゴール
標準JSON/RPCだけを使うビルドで、使われない旧正規化APIと専用依存・oracleが選択も実行もされない状態。

## ユーザーストーリー
- US1: 新規利用者として旧Node値再現の部品を含まない製品を使いたい。不要な複雑さと保守対象を減らせるから。（AC1, AC2）

## 対象範囲
protocol json_values専用module/公開feature/ryu-js依存、専用2試験と値fixtureを削除し、current資料と進捗を同期する。raw_jsonはconfig/approval/stateの利用が残るため次leaf、端末と旧tools全体も別task。native JSON/frames/RPCの仕様は変更しない。

## 機能・非機能要件
- F1: 旧ECMA正規化を呼ぶ公開APIとfeatureを削除、代替alias/adapterなし。専用依存と専用oracle試験入力も削除。
- F2: native JSON/frames/RPCとNode/native拡張の通常機能がビルド・検証できる。
- F3: full/autonomous aidev、task別local commit、重要taskcheck/cross/fresh finalと外部committed smoke。途中pushなし、稼働環境不変更。

## 完了条件
- [x] AC1: 旧module/feature/専用試験/専用fixture/ryu-js依存がcurrent sourceからなく、残る旧処理の範囲が明記される。
- [x] AC2: native JSON/frames/RPC試験と全consumer compiler/static、外部native smoke、独立reviewが成功する。

## 未確定事項 / 調査
全consumerとfixture/feature/依存参照をrootが照合し、raw_json等の通常機能を先に削除しない。
