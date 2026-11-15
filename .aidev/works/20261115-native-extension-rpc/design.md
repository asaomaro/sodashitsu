# 仕様: native拡張RPC

## 方針 / 対象
request/reply/controllerと全consumerを標準Value/Stringへ同時変更。旧型aliasやnormalizeへのbridgeを作らない。wireの通常ext.result/ext.error/ext.hello等の役割は維持する。対象はresearch A1–A8の約二十数file、旧共通module削除/config等は後続に分ける。

## 依拠する既存の事実
research A1–A8。request/reply全体、controller ports全体・model Pane/SessionSnapshot・pump process/panes/send_front、全型consumer/fixtureをrootが確認した。旧last-winsに依存するreason追記はValue置換へ変更必須。packet/worker/authority/revision/epochの既存所有は通常機能として保持する。native JSON coreのpure検証を公開すればsnapshot aggregate nodeをclone前に数えられる。

## Request / Decoder
`Request`はlifetimeなしの所有型、private method:String/id:Option<RequestId>/params:Option<Value>。method()->&str、id()->Option<&RequestId>、params()->Option<&Value>。RequestIdはprivate Valueでstring/numberだけを構築、as_value()->&Valueを公開。古いstring()->Utf16/number()->f64を残さない。Request/IdのDebugは内容を出さない。

parse_request(&str)はnative json::parseで1行4MiB/depth48/node65536を適用し、root objectを要求。topはmethod/id/paramsだけ、未知項目は拒否。method必須、非空UTF8/64文字以下かつ256bytes以下。idは省略可、存在時は同じ文字列制約か標準finite Number（i64/u64/f64を保持）、null/bool/containerは拒否。params省略可、存在時はobjectのみ。明示nullをmissingへ救済しない。重複・surrogate・非有限・BOM先頭・不正syntaxは拒否。

RequestErrorは固定分類（InvalidJson/NotObject/Method/Id/Params/Shape/Limit/TooLong/BadUtf8/Handler）と固定message。raw入力/params/keyを含めない。InvalidJson/BadUtf8はbad_line、TooLongはline_too_long、他はbad_request。旧IdNonFinite分類を削除し、Numberの有限性はcoreに委ねる。

Decodedもlifetimeなし。RequestDecoderのvalid parse時reset、handler_failed加算、20回のsticky stopとStopped継続を維持。未知method/通常BusinessErrorは加算しない。native requestがValueを所有しても、processはOutputPacketを関数scopeで実際のworker/handler処理完了まで所有する。

## Reply
ReplyLineはprivate StringでDebug非漏洩、as_str/into_string/enqueue_requiredを提供。旧ECMA Statsを削除。success(id,Option<Value>)はhandler値をmoveし、標準Valueのenvelopeを構成してnative encodeを一回実行する。idなしはNone（notificationに結果なし）。Noneのresultはfield省略、Some(Null)は明示null。failureは&str code/message、bad_lineは固定RequestErrorを標準serializerへ渡す。limits付き関数もnative json::Limitsだけを使う。

出力はOUT_QUEUE_BYTES-1（LF1byte）以下、完成Stringだけ返す。Outbox Required enqueueとLF課金の所有を維持。部分出力をenqueueしない。encoder failureでbad-lineを勝手に加算しない。旧quote/NormalizedJson/Utf16String/独自数値出力は使わない。

## Controllerの型 / 予算
HandlerResultはResult<Option<Value>,BusinessError>。BusinessErrorはString code/message、Debugは長さのみ。Features.displayはValue、methods/eventsはString集合。feature名は既存ASCII形式64bytes以下、methods64/events8、ext.features/ext.panes必須。displayはobjectでfeatures array/scriptEnabled bool/limits objectが必須。native有界検査はserialized64KiB/depth46/node(MAX_NODES-256)で行い、外側envelopeの深さ/nodeを予約する。hello/resultはValueを構成し、必要時encodeする。

Paneはprivate JSON証明型を持たず`value:Value`へ直接変更する。SessionSnapshot validationは既存workspace/UUID/所属/identity/個数とserialized合計4MiBを維持。追加でpane Value depth46、aggregate node(MAX_NODES-64)を事前検査し、外側pane一覧/responseの深さ/nodeを予約する。id/workspaceIdはValue内の標準Stringとの一致を要求する。is_uuidはcanonical形式の非nilを要求する。

protocol::jsonに`validate(value: &Value, limits: Limits) -> Result<usize>`を公開する。これは構造depth/nodeと単独文字列の明白なbyte超過を検査し、使用node数を返す。完全なserialized byte検査はencodeが担当する。既存private検証walkを再利用し、encoderも同じ関数を使う。snapshotはclone前に各Valueとaggregateを数え、無制限なarray cloneを作らない。pane一覧のclone/構築はvalidated snapshotの有界な範囲だけとする。

## scope / owned event / 転送
Authority/epoch/pane/revisionのfence、accepted worker/packetの所有、転送直前再検査は変更しない。pane一覧はscopeでfilterしてValue arrayへ、revisionをmetadataに保持する。scope変化後のstale replyはnot_found、pane一覧はrebuild、無権限actionは捨てる。

OwnedEvent::from_value(Value)へ変更し、64KiBとnative値制限で検証する。display.actionは許可scopeでだけ転送。display.closedはtype/paneId/name/reason/atの公開identityだけを再構成し余分なdataを捨てる。scope外のpane_closed/out_of_scopeに限る既存特例を維持。reasonを変更するときはValue objectのfieldを置換してencodeし、文字列への重複key追記/last-winsへ依存しない。

## Features / consumer / 試験peer
hostのjson-values featureを削除し、request/replyをjsonで提供、controllerはjsonを使う。全cfg/Cargo required-feature/scriptを同期し、旧feature aliasは残さない。protocol旧module自身のfeatureは後続削除まで残るがRPC runtimeは依存しない。

tests requests/reply/controller_modelの旧oracle比較部分とcontroller_runtimeの非有限/孤立surrogate前提をnative正負へ置換。通常のlifecycle/権限/所有試験は残す。examples request/input/json_boundary/controllerとRust bin fixture、Node peersをcurrent標準値へ直接更新。必要なJSON peer casesはsource採取ではなく手製native fixtureとし、値を比較し旧byte一致を要求しない。整数の厳密性はnative unitで確認し、Node peerの通常IDはstring/安全な整数を使う。

## エラー / 所有
JSON成功は操作の認可ではない。Portsはtrusted adapterで、side effect直前のAuthority guardを使いcallbackの同期再入を避ける既存規約を維持。handler panic/取消/失効/worker poolの受理済意図を旧型撤去で失わない。実server/serviceは後続。

## AC対応
- AC1: native request/replyの手製JSON/Valueで整数境界/Unicode/id/params/unknown/duplicate/limit/serializeを試験し旧RPC型依存をaudit。
- AC2: bad-line reset/sticky stop/handler失敗、notification/unknown business/error/出力limitとqueueをnative試験へ用意。
- AC3: 既存controller scope/epoch/revision/送信前guard/packet・worker取消を全consumer更新後に実行、owned closed公開identityとreason置換も試験。
- AC4: memoryのproduction RPC例と隔離Rust/Node peer、scoped clippy/fmt/workspace check、committed外部smoke、重要taskcheck/cross/fresh final/task commit。次config/旧module撤去へ継続。

## 構造評価
複数componentの公開型とborrow→ownの境界、serialized snapshotの予算/authority転送が跨るためarchitectureを実施する。
