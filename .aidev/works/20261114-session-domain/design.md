# 仕様: session domain互換

## 概要 / 依拠
research A1–A6の原典schemaを純粋Rust crate sodashitsu-domainへ移す。frozen ASTを副作用無しに実行したoracleを保持し、通常ID/任意救済/strict所有を区別する。ファイルIOとserverの責務は含めない。

## 公開インターフェース
SessionDocument::parse(bytes: &[u8]) -> Result<Self, Error>。privateな正規化済みserde_json::Valueを所有し、as_value()/into_value()/to_json()を提供する。未検証ValueからのconstructやDeserialize実装は公開しない。ErrorはInvalidJson/LimitExceeded/InvalidSessionの固定分類で入力の文字列を含めない。session schema1だけ受理。

## データ / 正規化
required/optional/defaultとstrict/stripをprivate schema helperで表現する。関連型も同helperを使い、成功値だけ組み立てる。全入力の数値をJS binary64へ正規化し非有限はInvalidJson。整数表記差はJSON数値同値として比較。Unicode長はUnicode codepoint単位。ASCII regexは原典の末尾$を比較caseに従い再現し、終端LFも拒否する。UUIDはnil/maxまたはversion1..8/variant8..b、通常versioned UUIDは大文字hexも受理、max特殊値は原典同様小文字限定。deviceIdだけlowercase。nameはfull UUIDからu128 base36で生成して検証。

layoutはpane/splitの再帰構造、ratioは有限数値だけ。tabのview/displayが無い旧形式は原典と同じ緩い参照検査、ある場合だけleaf/worker/focus/zoom/anchor/viewsの集合整合を検査する。assistant/launchSettings/terminal以外の通常objectはunknown key除去。groups欠落[]、sidebar/repoGroupsのschema失敗はその項目のみ削除する。

## 有界性 / 互換差
固定MAX_DOCUMENT_BYTES=4MiB、MAX_JSON_DEPTH=48（object/arrayの入れ子）、MAX_JSON_NODES=131072。bytesの後、文字列/escapeを尊重する字句走査で容器depthをparse前検査し、serde parse後に全node（unknown含む）を数え、正規化・schemaへ渡す。serdeの既定再帰保護も維持。root以外でも深さ超過/巨大未知値を拒否する。原典はこの予算無しなので明記する。raw JSONの重複keyは最後の値、JS数値の丸めを保持。不正UTF8/JSONは拒否。

## 依存 / エラー / 制約
新domainはserde_jsonだけに依存（既存version）、persist/extension-host/transportへの逆依存無し。UI/credentials/PTY/実state不変更。入力の出所はcaller責務。原典より厳しい予算、およびescaped lone surrogate/未知fieldの非有限数値をInvalidJsonとする既知差2件はcorpus differencesと資料に記録する。起動/復元の認可をschema成功だけで与えない。

## 検証 / AC対応
- AC1: tools/compat/session/capture.mjs/oracle.jsonを再現し、7sourceのhash/HEAD/tracked cleanをrootで再照合。110caseから必須/optional/strict/数値/Unicode codepoint/UUID/参照枝を拡充する。
- AC2: integration testで全case accept/rejectと成功JSON数値同値比較、byte/depth/node/不正JSON/数値丸め/秘密非漏洩を検査。release exampleで外部fixtureから同corpusを検証する。
- AC3: 上流doccheck、状態schemaT2 taskcheck、cross、workspace fmt/clippy/test/default/release、committed外部15smoke、fresh finalreview/修正再review、task別local commit。親T6は部分完了のみ。

## 構造判断
新domain責務と複雑な関連schemaを導入するためarchitectureを実施する。typed mutable modelより検証済み不変JSON文書を先行し、後続domain mutationは別境界で実装する。schemaとapplication stateを混同しない。
