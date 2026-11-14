# 仕様: 予算付きJSON値と拡張応答

## 概要 / 方針
JSON.parse後の値をJSON.stringifyした形へ、Rustのopt-in APIで正規化する。構文はRawValueへ委ね、その証明を受けた入力だけを構造索引/反復walkerへ渡す。object metadataをflat arenaに置き、再帰treeと子孫の二乗scanを避ける。原典の数値/UTF16/key順と、responseの欠落/null/idなしを維持する。

## 依拠する既存の事実
research F1–F10/A1–A5。原典file/型/送信とhashはresearch-sources.json、数値4113の候補probe、Node deep131072成功、既存visitorのdepth4096でnested raw16MBという観測を出所にする。primitive quoteはraw_jsonの既存41oracle、idの妥当性はRequestId private constructorに依拠する。出力/queue上限の根拠は原典ExtensionProcess.sendと既存Outbox。

## 対象 / feature
protocolへjson-values feature=[json,optional ryu-js=1.0.3 default-features=false]とjson_values moduleを追加する。extension-hostへjson-values=[json,protocol/json-values]とreply moduleを追加する。default std-onlyは維持。既存RawJson/UTF16の内部quote/iteratorを共用可能にする。JS runtime、server routing/起動権限/controllerは追加しない。

## API / データモデル
- Limits {input_bytes, output_bytes, scratch_bytes, work_units}。default（incoming wire値）は4MiB/8MiB/64MiB/512Mi。Limits::outbound()は8MiB/(8MiB-1)/64MiB/512Miでreplyの既定profileに使う。input/output/scratchはusize、workはu64。input上限はspanのu32（構造frame用の予約bitを除く30bit）に収まる値だけを許す。加算/掛算はchecked。不正設定/予算超過は固定ErrorKindで拒否する。
- normalize_text(&str, Limits) / normalize(RawJson, Limits) -> Result<NormalizedJson, Error>。text版は入力上限を検査してRawValueで検証する。RawJson版もサイズ/作業予算を確認する。NormalizedJsonはprivate owned compact JSONでas_str/into_stringと安全なstatsだけを公開、Debugは本文を出さない。
- ErrorKindはInvalidJson/InvalidLimits/InputLimit/OutputLimit/ScratchLimit/WorkLimit/Allocation/Internal等。元本文/利用者path/idをerrorへ保持しない。失敗はowned出力を破棄し、callerへ部分JSONを返さない。
- Statsは実際に課金したwork、scratch reservationのpeak、container数/深さ/出力byte数など。allocator overheadやRSS上限を保証する値ではない。
- reply::success(request_id: Option<&RequestId>, result: Option<RawJson>, Limits) / failure(id,code:&Utf16String,message:&Utf16String,Limits) -> Result<Option<ReplyLine>, Error>。id NoneはNone、success result Noneはproperty欠落、Some(null)は明示null。ReplyLineはprivate owned JSON payload（LFなし）でOutboxへmoveできる。
- reply::bad_line(RequestError, Limits)はidなしのext.errorを生成する。既存code/messageを使う。RequestId文字列はUTF16 quote、数値はfinite f64のECMAScript表現へ。動的error code/messageもquoteし改行を注入させない。
- 完成payloadだけをOutboxへ渡す。response defaultはoutbound profileを使い、最終LFを含め8MiBに収めるためpayload最大8MiB-1。Limitsの出力枠がそれより小さければ小さい方。既存Outbox/try_send_lineがLFを持つ責任は変更しない。

NormalizedJsonはwire表現であり、native handlerの型/権限検査用JS値ではない。handlerはRawJsonのlast-wins/UTF16とf64（非有限も含む）を解釈する。数値semantic helperはJSON numberをf64へ写し、有限性の要否はcallerが判断する。null化はwire出力/forward時だけ行う。

## 正規化の順 / 数値 / 文字列 / 順序
1. 入力予算→RawValue構文検証（text版）→container索引→反復処理→成功時だけowned JSONを公開する。
2. container索引はvalidated text内のquote/escapeを飛ばし開始/終了offsetをu32で保持する。構文の受理/拒否はRawValueだけが行う。子spanはcontainer索引/primitive/string境界から取得し、UTF8境界を壊さずcheckedに切り出す。Internal errorでもpanicせず出力を破棄する。
3. arrayは子spanを順に処理し、全要素のVec/treeを持たない。objectはraw key/value spanとordinal/array-indexだけをfield arenaに置く。key比較はUTF16 units。duplicateをlast value/first creation positionへ集約し、array-index昇順→他keyのfirst ordinal順で出す。0..4294967294のcanonical decimalだけをindexとする。__proto__/constructor等も単なるown keyで、コードを実行しない。
4. 数値はf64へ丸め、is_finiteならsafe ryu-js::Buffer::format_finite、非有限ならnull。-0は0。独自のfloat decimal formatterを作らない。
5. quoteはUTF16を保持する。制御/quote/backslashと孤立surrogateをescapeし、有効pairはUTF8へ。既存Utf16String::to_json_stringと内部Emitterを共用し、bounded writerへ直接書く。巨大なescape済み仮文字列を先に作ってから上限検査しない。

## 予算 / 所有 / 異常系
入力はborrowし、返却値は所有する。構造索引、index用stack、walker frames、object fieldsのflat arenaとそのcapacityをscratch reservationへ計上する。一時string/UTF16を所有するなら同じtrackerへ課金し解放する。Quoteの小さいstack bufferやryu固定buffer、allocator overheadはheap reservationとは区別する。

RawValue validationの内部scratchはsourceの反復ignore_valueに依拠して、text版の検証前にmax(8,input bytes)をworst-case reservationとして予算から取り、検証後に解放する。これは借用StrRead/RawValueで木や文字列をmaterializeしない経路のnesting byte stack（容量増加を含む）に対応する。RawJson版は既に検証済みなのでこの検証を繰り返さない。構造索引とwalkerは再帰しない。object metadataはobject完了後にarenaをtruncateし、入力spanの生存を越えて借用しない。成功/失敗/途中Dropはflat Vec/Stringをdropし、再帰dropを生まない。

scan/文字列decode/key比較/数値token/出力などにworkを課金する。比較途中の予算切れをpanicや一貫しないsort comparatorで逃がさず、fallibleな有限sort手順で固定errorへ伝える。container索引lookupも有限の二分探索等を使い、lookup回数/比較を課金する。try_reserve系を使い、容量増加もscratchへ反映する。

normalizerとresponse builderが別々のowned出力を持つ場合、その両方（既定Limitsの場合は最大16MiB）と既存Outbox8MiB/transport8MiBは別の保持領域であることを明記する。scratch64MiBを全system RAMや全queue込みとは表示しない。高負荷の処理は将来hostの有界worker/packet permit所有で呼ぶ責任があり、任意のasync handlerから無制限spawnする導線を作らない。

予算超過はcallerが拒否/停止する明示error。response完成前の失敗をOutboxへ押さず、decoder.handler_failedを自動加算しない。非破棄応答がOutboxへ入らない場合は既存StopRequired契約に従う。idなしのsuccess/failureは応答を作らない。bad_lineは要求idに結び付かないext.errorを生成する例外である。上位hostのrunId/epoch再確認と承認/scopeは後続。

## 受入基準との対応 / 検証入力
- AC1: F2/F5/F6とF7 prototypeを入力に、原典builtin parse/stringifyから固定goldenを採取。整数/float丸め/極端な指数/閾値/-0、制御/BOM/UTF16lone/pair、数値index/非index/duplicate/__proto__/array/objectを比較。
- AC2: F3/F4の原典bodyを不変のextract/型消去で実行し、success/failure/undefined/null/idなし、有限id/UTF16、bad_line9種のJSON bytesと形を比較する。
- AC3: F8/F9を入力にdeep131072と、旧4MiB範囲の重い入力でstack/予算/partial出力の不変条件を試験する。限界を超えた有効JSONを拒否する場合は追加差として記録。容量/step計測とdefault依存/採用licenseを確認し、formal性能とは分ける。
- AC4: A2/A5からrequest decoder→normalize→reply→Outbox→実Node/native echo fixtureのrelease往復を構成。未知method/business errorはbad-linesを増やさず、上限時に未完成行を送らないことを確認。workspace/外部全smoke/taskcheck/cross/final review、未完了hostの境界を記録。

## 複雑度
内部の索引/fields/frame/output予算とprotocol→reply→outboxをまたぐためarchitecture工程を挟む。数十fileの大きなrouting実装は同じworkへ混ぜない。
