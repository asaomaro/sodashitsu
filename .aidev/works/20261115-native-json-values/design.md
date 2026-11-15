# 仕様: native有界JSON値

## 方針 / 対象
protocol::jsonを新規に定義し、標準serde_json::Valueをparse/encodeする。旧raw_json/json_valuesへ委譲せず、UTF16/ECMAの型や別名を公開しない。consumer切替は次leafへ分ける。対象はprotocol module/Cargo/試験/example、smoke/config/docs/親進捗。

## 依拠する既存の事実
research A1–A6。protocolのjson feature/serde依存は存在、Valueのvisitor生成（registry value/de.rs:22–145）は通常parse中にnode制限しない。serde_core de/mod.rsのSeed/Visitorで生成前に制限可能。domainの有界writerとnative5入口は再利用可能な方針で、旧JSONのconsumerはrequest/reply/controller/config等に残る。

## API / 上限
- `json::parse(bytes:&[u8],limits:Limits)->Result<Value>`。
- `json::encode(value:&Value,limits:Limits)->Result<String>`。部分文字列を返さない。
- Limitsはinput_bytes/output_bytes/max_depth/max_nodesのpublic構築値。validateで各値1以上、硬い上限以下を要求。
- 硬い上限MAX_INPUT_BYTES=4MiB、MAX_OUTPUT_BYTES=8MiB、MAX_DEPTH=64、MAX_NODES=65536。defaultは4MiB/8MiB/48/65536。
- depthはValue treeのroot=1、array/objectの子Valueへ進むたび+1。空containerは1。nodeは各Valueを1件、keyはnodeへ加算しない（entryの子Valueが加算され、key bytesはinput/output上限対象）。
- ErrorはInvalidLimits/InvalidJson/DuplicateKey/InputLimit/OutputLimit/DepthLimit/NodeLimit/Allocationの固定enumと固定message。エラーにraw input/key/valueを出さない。

## parser
limitsを検証しbyte長を最初に拒否。serde_json::Deserializer::from_sliceとDeserializeSeed/Visitorを使用し、各seedがdepth/node予算を先に消費してからdeserialize_anyする。array/objectは子seedでのみ生成し、無制限のfrom_slice<Value>後の検査にしない。入力は完全な1つのJSONとしてend()まで確認、末尾空白以外を拒否する。

visitorは標準bool/null/i64/u64/f64/String/Vec/Mapだけを生成。有限でないnumberや不正syntax/UTF8/孤立surrogateは拒否。i64/u64の範囲内は整数として保持し、浮動小数点と範囲外の整数表記はserdeの通常Number処理に従う（任意精度の整数機能は追加しない）。float_roundtripでf64のbitを保存再読込できるようにする。JS binary64への全数値変換はしない。

map keyは標準String、同じ解釈値のkeyを2回見たらDuplicateKey（Unicode escape表記違いも含む）。通常の__proto__等を削除せず、serde内部名を特殊JSONとして扱う分岐も持たない。BOMの除去/不正文字置換/UTF16/独自キー順/JS数値出力は行わない。Mapの通常の順序・標準serializerを使用する。

深さ64以下で戻るためpartial treeのdropも有界。array/objectのsize_hintを信頼して巨大reserveしない。String/keyの最大割当はinput byte上限、treeのnode生成は65536以下で止める。allocatorの通常確保失敗で回復できる保証は追加せず、出力writerのtry_reserve失敗だけAllocationで返す。

## encoder
既存Valueも再帰検証し、root1で同じdepth/node上限を適用。深さ判定を子の走査前に行い、node上限を超える巨大containerはlenで先に拒否できる。String/keyが出力上限を単独で超える場合も早期拒否する。未検証Valueのparseや旧normalizeへ戻す処理はしない。

検証後、標準serde_json::to_writerに有界Vec writerを渡す。追加前にoutput byte上限を検査。reserveは幾何成長を上限内に抑えtry_reserve_exactを使い、終了時に過剰capacityを縮めてStringとして返す。書出中のOutputLimit/Allocationは記録して固定errorへ戻し、部分byte列を呼出側へ公開しない。JSON escapeは標準serializerのみ。出力には文字列内のraw LF等が残らず、後続NDJSONへそのまま渡せる。

## 検証 / 導線
手製Value/JSONを使い、通常scalar/object/array/Unicode/BOM文字/escape/__proto__/private名/整数境界/f64/negative zeroをroundtrip。不正UTF8/syntax/BOM先頭/surrogate/overflow/duplicateの拒否、input/output/depth/node/limitsのexact/overを検証。大量ノード入力はtailの不正syntaxより先にNodeLimitが返ることで、構築途中での上限検査を確認する。encoderもtyped Valueで同じ境界を試す。error/Debugに内容を含めないことを確認する。

production native_json_smoke（json featureのみ）を追加、scripts --jsonを登録し既存5入口とcommitted外部smoke。docs/native-json.mdへ仕様、親T2へ部分進捗/次consumer切替を記録。旧oracle一致は受入にしない。

## AC対応
- AC1: 手製JSON/ValueでUnicode/escape/整数/f64と標準キーをparse→encode→parse比較、float bitも確認。
- AC2: raw byte列とlimit mutationの正負、node超過後に不正tailを置いた入力で解析途中の拒否を確認。
- AC3: typed Valueの深さ/node/byteとwriter境界、固定Errorの内容非漏洩、成功だけStringが返るAPIを点検。
- AC4: scoped tests/clippy/fmt/workspace compiler check、production json feature例、committed外部6入口smoke、taskcheck/cross/fresh final/local commits、次request/reply/controller切替へ継続。

## 構造評価
単一純粋moduleのparser/encoderで新規runtime component/所有関係を追加しないためarchitecture工程は追加しない。重要な生成中の容量境界はtaskcheck/fresh finalで点検する。
