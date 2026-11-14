# レビューガイド: 拡張要求decoder

RawJsonが構文だけを検証し、extension-host requestがmethod/id/paramsのheaderと不正行状態を扱う。元のline packetを保持している間だけparamsを借用する。85headerと4state traceの旧実行結果を比較した。

UTF16のlone surrogateとf64のoverflow判定はJS互換上の要点。RawValueのiterative skipで深いtreeを作らず、未知keyもallocしない。paramsの任意JS値正規化は将来のforward/reply境界で扱う。通常method errorはbad-lineへ加算しない。

`crates/protocol/src/raw_json.rs`→`crates/extension-host/src/request.rs`→`examples/request_smoke.rs`の順に読む。実smokeはfixtureのみで、登録/承認/実hostの代用ではない。default feature依存を増やさず、全OSやformal性能の成立は未主張。
