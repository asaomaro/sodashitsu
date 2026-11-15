# 調査: 旧正規化の削除

## 調査結果 / 根拠
rootがRPC完了111899cで全cratesとscripts/tools/fixturesの参照をrgで確認した。cratesの旧json_values参照はprotocol自身lib/Cargo、専用2試験だけ。tools/scriptsにjson-values fixture参照なし。現在のRust/Node JSON peerは手製fixtures/process/native-rpc.jsonだけを使用。

## 実装アンカー
- A1: crates/protocol/src/json_values/{budget,emit,index,mod,number,sort,walk}.rs全体を直読。非有限→null、ryu-js有限数、UTF16 quote、重複last-wins/array-index並べ替えの専用実装。他のnative moduleからのconsumerはない。
- A2: crates/protocol/src/lib.rs末尾json-values cfg/export、Cargo.tomlのfeature/ryu-js依存、Cargo.lockのryu-js packageとprotocol依存行。native jsonとraw_jsonのexportは独立。
- A3: crates/protocol/tests/json_values.rsとjson_primitives.rs全体を直読。旧数値/UTF16/重複/極深treeのoracle専用。fixtures/extensions/json-values.jsonはこれら専用。fixture冒頭/末尾のsource/hashと全参照を確認。現native_json/frames/reply/requests試験は別。
- A4: docs/native-json.md/extensions-rpc.md/compat.md/migration/progress.mdと親native-sodashitsu tasksの残存module説明。次config/raw_jsonへの未完了範囲は維持し、json_values物理削除だけを完了とする。

## 実現性 / リスク
利用先のないmoduleの削除であり、新しいAPIは不要。raw_json/UTF16やconfig schemaは別の利用があるため一緒に消さない。標準serde serializerのfloat_roundtripは維持。

## 実装時の注意 / designへ
旧fixture/比較試験は実行せず削除。履歴/aidev証跡・固定参照・実stateは不変更。lock更新はoffline cargoで不要depだけを除き、他依存更新を検査。native単体+全consumer check/staticと外部既存7入口で退行を確認する。
