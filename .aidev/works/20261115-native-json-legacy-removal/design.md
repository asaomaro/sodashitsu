# 設計: 旧正規化の削除

## 方針 / 根拠
research A1–A3でconsumerが専用試験に限られることをroot確認済み。未使用旧moduleを代替なしで削除する。標準jsonとframes、raw_jsonのAPIは変更しない。raw_jsonは次config/approval/state consumer切替後に別途撤去する。

## 変更
- A1の7実装fileとA3の2専用試験、fixtures/extensions/json-values.jsonを削除。
- A2 libのjson_values export、Cargo feature json-valuesとoptional ryu-jsを削除し、offline cargo checkでlockfileから不要ryu-jsだけ除去する。旧feature aliasを作らない。
- A4のcurrent docs/親進捗を、旧正規化は削除済み・config/raw_json/起動整理は未完了へ同期。過去aidev記録は履歴として保持。

## データ / エラー / 構造
新規データ構造・IO・エラー・thread・adapterなし。旧feature指定はCargoが拒否する。標準JSON/RPCのshape/budgetやprocess/権限/所有は不変更。独立構造の削除で追加architecture不要。

## 検証 / AC対応
- AC1: root全crates/Cargo.lockとtools/scripts/fixtures consumer audit、feature不存在のcargo metadata検査、diff確認で対象module/dep/fixtureだけ削除。
- AC2: native_json9/frames5/requests6/reply5を実行、workspace all-feature all-target compiler、protocol/host clippy -D warnings、fmt、既存7production入口をcommitted外部worktreeでsmoke。重要T1 taskcheck、全差分cross、fresh finalとtask別local commit。親全体未完成を明記。
