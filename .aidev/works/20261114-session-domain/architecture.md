# 構造: session domain

## 概要
純粋な文書境界を新crate domainへ置く。既存persistのIOはdomainから呼ばない。後続serverが両者を組み合わせる責務を持つ。

```mermaid
flowchart LR
  Bytes[caller bytes] --> Budget[domain budget / JSON parse]
  Budget --> Numeric[finite binary64 normalize]
  Numeric --> Schema[private schema normalizer]
  Schema --> Document[immutable SessionDocument]
  Oracle[frozen AST capture corpus] -. test .-> Document
  Server[future server] -. consumes .-> Document
  Server -. IO .-> Persist[existing persist]
```

## モジュールと責務
- crates/domain/src/lib.rs: public document/Error/固定budget、parse前depth走査とparse後全node計数/finite数値。成功Valueをprivate所有、as_value/into_value/to_jsonだけ公開。
- crates/domain/src/schema.rs: object Field/check helper、必須/optional/default、strict/strip。layout/tab/workspace/rootを組み立て、関連plugin/view/assistantも検証する。
- crates/domain/src/scalars.rs: Unicode codepoint長、ASCII regexの終端LF拒否、UUID/version/variant、assistant base36 name/kind/launchSettingsの値制約。
- tools/compat/session/capture.mjs/oracle.json: rootによるfrozen AST抽出の独立比較入力。runtime crateへ依存しない。
- crates/domain/tests/session.rs: 全oracleの受理/正規化比較とbudget/JSON境界。examples/session_smoke.rs: release corpusの実読み込み検証。外部fixtureだけを読む。

## データ / 呼び順
不正入力はError固定分類で失敗しdocumentを作らない。budgetは未知keyも含む全入力へ先に適用するため、layout/repoGroupsのcatchで無限構造を隠さない。schema内では任意2項目の型不正だけ救済し、全体必須field/strict違反/関連参照はInvalidSession。
DocumentはClone可、可変参照/unchecked constructor/Deserializeは提供しない。serde Valueを公開するのはschema1の未知key除去後の相互運用に必要なため。型付きmutable state/ID発行/復元修復は後続境界で扱う。

## 依存 / 判断
domain -> serde_jsonだけ。workspace登録とlockには新crate分のみ、registryの依存版は変えない。従来schemaのoptional/catchと厳格な関連構造を正確に扱うため、serde deriveのみで黙ってdefaultする案は採らない。汎用JSON Schemaエンジンを追加せずprivate小helperで原典を明示する。

## tasksへの申し送り
T1 corpus拡充/root primary監査、T2純粋domain+比較tests（重要taskcheck）、T3release入口/docs/台帳/全体checks、T4外部smoke/最終review/local着地。T1はfixtureのみcross/final、T2はschema/状態の点検、T3製品schema変更ならT2へ戻す。公開予算による原典差はdocsへ明記。
