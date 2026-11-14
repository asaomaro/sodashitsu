# 調査: 拡張要求とJSONの原典互換

## 問い / 判明した事実
- F1: protocol/src/extension.ts:354 parseExtRequestはJSON.parse後にobject/method/id/paramsを順に検査する。method/id文字列の長さはJS UTF16 units、unknown field無視、duplicateはJSON.parseのlast wins。idだけfinite検査、params内overflowはこの関数では拒否しない。根拠: 同parseExtRequest/isPlainObject（fixtureのsource hash）。
- F2: 原典JSON.parseは孤立surrogate escapeを文字列/キーに保持する。serde_json::Valueで全treeにするとこの領域やoverflowで結果が変わり得る。原典をrootが直接実行した85headerケース/4counter traceはfixtures/extensions/requests.json。
- F3: ExtensionProcess.ts:353 handleItemはtoo_long/bad_utf8/parse errorをbadLineにし、valid parseでbadLines=0にしてからhandlerを呼ぶ。handlerがthrowしたらbad_requestを1加算する。したがってvalid parse+throwだけを繰り返しても毎回1へ戻る。この順序を変更しない。:695 stopは稼働中ならstopReasonを同期設定し、以後pump/inputOpenが処理しない。
- F4: serde_json1.0.154 src/de.rs ignore_valueはscratch Vecによるiterative skip、ignore_integer/exponentは数のmaterializeをしない。read.rs ignore_escapeはhex4digitを消費するがsurrogateをRust charへ変換しない。de.rs MapKeyDeserializer::deserialize_newtype_structはRawValueを扱う。raw_value featureでkeyもvalueも借用できる。根拠: キャッシュ原本の実hashはrawvalue-library-manifest.json。
- F5: rootがserde_json raw_value/serde1.0.229の独立probeを実行し、孤立surrogate key、1e400、duplicate header、32768levelsをRawValueとmap visitorで読めることを確認した。source/outputはrawvalue-probe.rs/.txt。unbounded_depth featureも独自JSON文法parserも不要。

## 実装アンカー / 影響範囲
- A1: protocol/src/extension.ts parseExtRequest/isPlainObject/3定数、ExtensionProcess.ts handleItem/badLine/errorKind。capture-request.mjsはAST textをbody無変更で切出しTS型消去だけ。wrapperはhandler/log/send/stopのstubと停止後のskipを提供する。
- A2: crates/protocol/Cargo.toml/lib.rs、新raw_json module。全体architectureのJSON envelope責務に合わせ、RawJson/Utf16Stringの共通部品はprotocolへ置く。
- A3: crates/extension-host/Cargo.toml/lib.rs、新request moduleとLineItem（lines.rs）、flow::BAD_LINES_MAX。
- A4: 既存process::spawn/OutputPacket.item、native fixture/Node fixture/smoke。jsonを明示featureにしtest-supportから選択する。

## 実現性 / リスク
- 深いpayloadはRawValueで検証・借用し、全tree/再帰dropを作らない。最悪depthのscratchは入力長に比例する。ネットワーク側は既存4MiB line codecの後に呼ぶ責任を持つ。
- raw paramsはJSON.parse後のJS objectではない。forward/reply境界で必要なJS stringify互換（overflow→null、duplicate等）の正規化は後続。今回のoracleはheaderとparse decisionだけを比較し、任意payload正規化は主張しない。
- 内部dispatch障害と通常のmethod errorを同じカウンタに混ぜない。callerはvalid event処理後に内部handler failureだけ報告する。
- GUIなし、実host/全method/承認/scope/rate連結や他OS実機は今回の外。

## designへの申し送り
RawJsonはprivateなvalidated RawValueを包み、object visitorはkey/valueもborrowする。headerのUTF16 decodeを6/64unitsで早期停止して巨大なunknown key/headerを複製しない。検証をdelegated source照合へ任せず、原本hash/HEADをrootが確認する。
