# 仕様: 拡張要求のheaderと不正行状態

## 概要 / 方針
JSON syntaxは既存serde_json RawValueへ委ね、JS headerのUTF16意味を小さい型へ保持する。paramsを全treeへ展開しない。共有RawJson/Utf16Stringはprotocol、拡張header/連続不正行はextension-hostへ置き、既定featureはstdのままとする。

## 対象範囲
workspace serde依存宣言、protocol Cargo/lib/raw_json.rs、extension-host Cargo/lib/request.rs、oracle/tests、test-support fixture/smoke/docs。非同期controllerやmethod-specific schemaは追加しない。

## 依拠する既存の事実
research F1–F5/A1–A4。原典parseExtRequestの順序/定数とhandleItemのreset順序はrequests.jsonのhash/AST sourceに固定。RawValueのpinned実装とprobeは現workのlibrary manifest/probe output。LineItemとflow::BAD_LINES_MAXは既存Rust。

## API / データ構造
- protocol feature json=[optional serde/serde_json raw_value]、RawJson<'a>（private borrowed RawValue）、parse_raw(&str)->Result<RawJson,InvalidJson>、kind()/as_str()/visit_object_fields(callback)。非object/内部parse failureは固定error。key/valueをRawJsonで借用する。Debugは内容を出さずkind/bytesだけ。
- RawJson::string_utf16(max_units)->Result<Utf16String,TextError>。UTF8 literalはencode_utf16、\\uXXXXはunitのまま保持。NotString/TooLong/InvalidString。Utf16Stringはunits()/matches(&str)とstrict UTF16→Stringを提供。header/keyは6/64unitまでしかallocateしない。
- extension-host feature jsonはprotocol/jsonを選択、test-supportはjson+process。parse_request(&str)->Result<Request<'a>,RequestError>。Requestはmethod:Utf16String、optional id（private string/finite f64）、optional raw params。getterだけ公開し任意payloadのSerializeは実装しない。
- RequestErrorは固定code/message（原典と一致）。RequestDecoderはbad_lines/stoppedを保持し、decode_line(&LineItem)->Decoded::{Request,Fault,Stopped}、handler_failed()->Fault、bad_lines()/stopped()。Faultはerror/stop_required。

## 振る舞い / 順序
1. 全JSONをRawValueで検証。不正syntaxはbad_line。valid nonobjectはbad_request。
2. object visitorでkeyをUTF16最大6unitsへdecodeし、method/id/paramsだけlast winsで借用。unknown keyは捨てる。header検証はmethod→id→paramsの順。
3. method文字列1–64 UTF16 units。idはfinite numberまたは1–64 UTF16 unitsの文字列。id=null/type違いは拒否。overflow numeric idは原典のfinite専用message。id欠如とparams欠如を維持し、paramsがあればobjectのみ。
4. 原典同様、surrogateは組合せの正否を理由にheaderから落とさない。unknown keyのsurrogateやparams内overflowもsyntax errorにしない。numeric idはf64でJS Numberの丸め/-0を保持する。
5. LineItemのlong/UTF8/parse失敗はbad-lineを増やし、20でsticky stop要求。有効parseはhandlerを呼ぶ前の0reset。handler_failedは内部障害だけを1加算する。通常method errorをbad-lineと呼ばない。stopped後はDecoded::Stoppedで復活/追加error送信しない。
6. Raw API自体は入力sizeを決めない。hostは4MiB LineReaderの後に呼び、borrowed paramsが必要な間はline packetの所有/予算を保持する。handlerへ無制限task/cloneを作る入口は追加しない。

## エラー / 限界
原典と同じ9種の固定error message/codeを返し入力内容をログしない。RawJsonのborrowは正規化されたJS objectを意味しない。forward/reply/canonical serializationは後続責務。JSON grammarを自作せず、UTF16のstring decodeだけを実装する。

## 受け入れ基準対応 / 入力出所
- AC1: 入力は原典parseExtRequestを実行した85header oracle。UTF16 units/f64 bits、params present、code/messageを全件比較。duplicate/unknown/長さ/overflow/surrogate/BOMを含む。
- AC2: 入力はpinned RawValue probeとRustの32768階層/borrow pointer/raw payload保持/巨大headerテスト。JSON treeやrecursive dropを作らないことをコード/テストで確認。params正規化を比較範囲から明示除外する。
- AC3: 入力は原典handleItem/badLineから4trace。19bad→valid→19bad→20stop、UTF8/too_long、valid+handler throwのreset順をRust stateへ全操作比較。
- AC4: 入力は実Node/nativeのrequest fixture（invalidUTF8/long/JSON/valid/reset/stop）、workspace checks/release build/外部smoke、task/cross/final独立review。task別commit後もuser指示通り継続。

## 複雑度
既存component境界の同期codec/state helperでpersist/新service/並行ownerは無い。全体architectureのprotocol責務に従うだけなので独立architecture工程は省略する。
