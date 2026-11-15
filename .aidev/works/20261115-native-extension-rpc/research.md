# 調査: native拡張RPC

## root一次確認 / アンカー
- A1: src/request.rs全体。Request<'a>はUtf16String method/idとborrowed RawJson params、重複last-wins/非有限lexeme/孤立surrogateを原典比較。全値native化でlifetimeと旧getterを削除できる。RequestDecoderのreset/20回sticky/handler_failedは通常機能として保持。
- A2: src/reply.rs全体。旧json_values::{NormalizedJson,Limits,Stats}に依存し、id/UTF16 quote/結果normalizeを組み立てる。標準Valueを一度の有界encodeへ渡す方式へ置換可能。OutboxへのLF一回課金とRequired enqueueは保持する。
- A3: controller/ports.rs全体とpump.rsのprocess/panes/send_frontを直読。handler/features/OwnedEventがNormalizedJsonに結合。processはOutputPacketを値として所有し、blocking worker/handler完了まで保持。authority/revision/pane/runの転送直前fenceを維持する。closed eventのscope外許可は公開identityのみへ落とす仕様を保持。
- A4: send_frontのclosed event書換えは文字列末尾へreasonを追加し、旧normalizeのlast-winsに依存する。新strict parserでは重複を拒否するため、Valueのfieldを置換してからencodeする必要がある。互換decoderを残す案は不要。
- A5: controller/model.rs Pane/SessionSnapshot::validateはNormalizedJson wireを持ち、合計4MiB/IDとworkspaceIdの一致/UUID/所属/個数を検査する。標準Valueへ変え、serialized byteとaggregate nodeも事前検査する。既存JSON coreの純粋検証/使用node数を公開して複数paneの総数を数えれば、巨大なcloneを作る前に制限できる。
- A6: rg全consumer: controller/runtime/model/pump/ports、tests requests/reply/controller_model/controller_runtime、examples request_smoke/input_smoke/json_boundary_smoke/controller_smoke、bin/fixture.rsとfixtures/process requests/json-boundary/controller peers。旧source比較だけのrequest/reply/controller model断片はnative試験へ直接置換。config/approval/state/launch parserはこのleafでは残る。
- A7: Cargoのhost json-values featureはreplyとcontrollerを旧protocol/json-valuesへ繋ぐ。request/replyともjsonで提供し、host json-valuesを削除して全consumer/script/cfg/required-featureを同期できる。protocol旧module自身とその試験の物理撤去は次の整理workへ分ける。
- A8: native-json-valuesのcoreは標準Value、入力4MiB/出力8MiB、depth48/硬64/node65536、生成前制限。RPCはoutputをOutboxのLF分1byte引いた上限にする。基本wireのext.result/ext.error/ext.hello等は通常APIとして維持し、型の旧表現を再現する必要はない。

## 実装方針へ
method/idは通常UTF8（64文字/最大256bytes）、number idはserde Numberを保持してu64をf64へ潰さない。paramsは所有Value（objectのみ）。Request/Id/BusinessErrorのDebugは本文をredactする。所有Valueになってもpacket/workerはlexical scopeで処理完了まで保持する。

Features/pane/owned eventもValue、encoded Stringは必要時に一回生成。snapshotは個別の有界検査とaggregate node/byteを先に検査し、無制限なValue array cloneを作らない。replyへ渡すhandler結果はmoveして二重cloneしない。scope/epoch/revision/accepted IOの通常安全性を優先する。

## 分割 / 残る領域
RPC＋全consumerをatomic切替（約二十数file）、旧json_values moduleの物理削除は後続整理、config等も別leafへ。親T2全体・実service/性能は未完了。
