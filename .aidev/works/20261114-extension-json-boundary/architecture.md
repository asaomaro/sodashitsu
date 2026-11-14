# 構造設計: JSONのwire境界

## アーキテクチャ / 依存
protocolが構文証明・UTF16・f64とwire正規化を持ち、extension-hostがRequestId/RequestErrorを応答へ結ぶ。host/controllerは将来、権限/scope/runIdを再確認して完成payloadだけをOutboxへ渡す。native handlerがwire正規化後のnullをschema入力として使うAPIにはしない。

```mermaid
flowchart LR
  packet[owned line / byte permit] --> header[Request decoder]
  header --> native[future native typed handler: RawJson JS semantics]
  header --> forward[JSON wire normalization]
  native --> response[reply success/failure / outbound limits]
  forward --> response
  response --> outbox[completed payload only / Outbox]
  outbox --> stdin[existing transport / LF]
  bad[RequestError] --> notify[bad_line ext.error]
  notify --> outbox
```

## モジュール / 責務
- protocol/raw_json: RawValue構文証明、UTF16 units/quote。内部quote emitter/units iteratorをprotocol内で共有する。既存のpublic parser/stringの出力は維持する。
- protocol/json_values/{mod,budget,emit,number}.rs: Limits/Error/Stats/NormalizedJson、checked work/scratch/output、safe ryu-jsのfinite formatter、JSON number→f64 semantic helper、bounded quote。非有限null化はemitでのみ実行する。
- protocol/json_values/{index,sort,walk}.rs: validated textのcontainer span索引、fallible in-place sort、flat field arenaと反復walker。RawValueの代替syntax validatorを作らない。
- extension-host/reply.rs: Option<RequestId>→対応response、undefined相当result欠落/null、errorと非対応ext.error。default outbound profileの最終payload8MiB-1制限。完成したReplyLineだけを返す。
- fixture/examples/scripts: rootが原典body不変のextract/型消去とNode builtinからoracleを作る。request→wire→reply→Outbox→Node/nativeのrelease往復。controllerの完成とは扱わない。

## 所有 / 公開契約
Normalizerは入力をborrowし、scratchと出力bufferだけを所有する。NormalizedJson/ReplyLineはowned/private constructorで本文Debugなし。入力のRawJsonが生きる間だけkey/valueの借用を保持し、成功返却後は借用を持たない。入力packet/permitをcallerが処理完了まで保持する。

Limits::default()はincoming wire値: input4MiB/output8MiB/scratch64MiB/work512Mi。Limits::outbound()は応答値: input8MiB/output8MiB-1/scratch64MiB/work512Mi。reply defaultは後者。custom limitsはcheckedで、30bit input span制限/overflowを検査する。idなしsuccess/failureは処理/割当せずNone、bad_lineは非対応ext.errorの例外である。

native handlerはRawJsonのnumberをf64へ解釈（非有限を保持）、文字列をUTF16へ、objectはlast-winsとして解釈する。JSON.stringify相当のwire値をhandler用materialized JS値と混同しない。getter/proxy/toJSON/循環等のJS runtimeを提供しない。

## 構造索引 / walker / object
1. text版はinput/workを先に確認し、RawValue検証のworst-case scratch max(8,input bytes)をreserveする。serde_json1.0.154のborrowed StrRead/ignore_value経路を使い、検証後に解放する。RawJson版は構文を再検証しない。
2. validated textを1回走査し、quoted string/escapeを飛ばしてcontainerの(start,end)を索引する。Spanはu32×2、index用stackはentry index。containerは開始順で並び、lookupは二分探索/比較課金。見つからない/境界不整合はInternal errorでpanicしない。
3. walkerはpending value span1件＋flat frame stack。array frameはcursor/endと初回印、object frameはremaining数/初回印だけを持つ。u32の予約bitでkind/初回を識別してinput offsetは30bitへ制限する。frame sizeは実size_ofで予算へ計上する。
4. object開始時に直下fieldをarenaへ集め、keyをUTF16で比較しlast value/first ordinalへ集約する。keyのraw tokenを借用するのでUTF16 keyの二重所有を避ける。比較は既存units iteratorを使い、構文済みでも失敗はInternalへ返す。
5. key/ordinalでfallible heapsort等のin-place有限sort、duplicate集約、JS array-index/first ordinalの順へsortする。sort途中のwork不足はResultで抜け、panicや不整合な比較結果で回避しない。
6. selected fieldsを逆順にarenaへ置き、次fieldをpopしてkey/valueを出す。親の未処理fieldはprefixに残り、子objectのfieldはそのtailへ積む。消費済みfieldを保持せず、object終了時にはそのblockは消費済み。one-fieldのdeep objectでも全階層分のkey Vec/heap objectを持たない。
7. arrayもobjectもstackを反復して閉じ、Rustの再帰call/drop treeを作らない。quoteはUTF16 unitsをbounded emitterへ直接渡す。number tokenはf64 semantic解釈後、finiteならryu、非有限ならnull。

## 予算と失敗 / 接続
workはvalidation/scan/token/key比較/lookup/sort/outputに課金し、checked subtractionで枯渇時に抜ける。scratchはindex/索引stack/frame/fieldsのcapacity×実sizeを合算、予約前に上限を確認する。try_reserve系を使い、実capacityも反映する。段階間で不要な領域を解放し、peakをstatsへ残す。固定小stack buffer/allocator overheadはheap reservationとは区別する。

失敗時は所有buffer/scratchを破棄し、partialなJSONや応答を公開しない。Normalizerとreplyが別々の出力を持つなら既定で最大16MiB、既存Outbox8MiB/transport8MiBとinput packetは別枠。scratch64MiBを全system RAM上限とは表示しない。

normalization/serialization上限は上位が明示拒否/停止する固定errorで、decoder.handler_failedを自動加算しない。response完成後だけenqueueし、非破棄が入らなければ既存sticky StopRequired。bad_line通知自体が枠へ入らない場合も無制限fallbackを作らない。

future hostはbounded worker/packet permitとrunId/epoch再確認を結線する。新moduleはasync無制限spawnのAPIを作らず、CPU/RAMのformal性能やcontrollerの権限成立を主張しない。

## 受入と分割への申し送り
T1 primitive budget/quote/number（共有module変更）、T2 indexed iterative normalizer、T3 reply/outbox接続は安全/公開契約の独立taskcheck後local commit。T4 release fixture/docsはcross/finalへ集約、T5全体検証はtest/reviewで消化する。deep131072と最大範囲/予算差/partial非公開、原典scalar/order/response bytesを検証。D4のwire/native値とoutbound profileはこの文書の独立点検にも含める。
