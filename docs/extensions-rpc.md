# 拡張のnative RPC

`extension-host`の`json` featureが所有するRequest/RequestIdと完成ReplyLineを提供します。Rust拡張と通常のNode拡張は標準JSONをNDJSONとして交換します。旧Node版の保存形式やJavaScript固有の値正規化は扱いません。行・ログは[stream仕様](extensions-streams.md)、JSONの生成前制限は[native JSON](native-json.md)を参照してください。

要求は`{"method":"ext.panes","id":"request-1","params":{}}`の形です。methodは必須、id/paramsは省略可能、その他のfieldは拒否します。methodと文字列idは1〜64 Unicode文字・最大256 UTF8 bytes、数値idは標準Numberです。i64/u64整数の精度を保持し、JSのbinary64へ丸めません。Node作者は安全な整数または文字列idを利用できます。idのnull/bool/containerと、明示nullを含むobject以外のparamsを拒否します。

入力は4MiB/depth48/node65536以内で生成前に制限します。不正UTF8/JSON/重複key/孤立surrogate/非有限数を拒否します。Requestは所有Valueを持ち、元の入力文字列を破棄した後も使えます。Debugと固定分類エラーに本文やidを含めません。

応答は`{"type":"ext.result","id":"request-1","ok":true,"result":[]}`、業務エラーは`ok:false,error:{code,message}`です。idなしの通知に結果は返しません。resultの省略と明示nullを区別します。handlerのOption<Value>を応答へmoveし、有界encoderで全体が完成してからqueueへ渡します。最終行はLF込み8MiB、Outboxは512行/8MiB。生成失敗で部分JSONを返さず、必須応答がqueueへ入らなければrunの停止を要求します。

不正入力は連続20件でsticky stopを要求します。正常要求を解析した時点でcounterを0へ戻し、内部handler障害だけをその後1加算します。未知methodや通常の業務エラーは連続不正へ加算しません。生成エラーもcounterを変えません。

`controller`はNode/nativeの子プロセス、承認、停止/再起動、scopeと通信を結びます。所有Valueになっても処理中のOutputPacketとbyte permitをworkerの実完了まで保持します。要求workerは2件、packet/queueは有界です。caller取消でも受理済み処理の所有を捨てません。JSONの成功だけで操作を認可せず、trusted Portsは副作用直前にAuthorityを確認します。

pane snapshotは最大workspace1024/pane8192/合計4MiB。各pane Valueのdepth46と合計node65536-64を一覧clone前に検査し、id/workspaceIdと所属を検査します。feature displayは64KiB/depth46/node65536-256とし、hello/result envelopeの余白を確保します。

run/epoch/pane/revisionは送信直前にも検査します。scope変更後はpane一覧を再生成し、stale replyを安全なnot_foundへ変更、権限外actionを捨てます。scopeを離れたpaneのclosed通知の特例はpane_closed/out_of_scopeだけです。closed通知はtype/paneId/name/reason/atのみへ絞り、data等の余分なfieldを破棄します。reason変更はobjectの値を置換します。

```sh
./scripts/smoke --rpc
./scripts/smoke --requests
./scripts/smoke --json-boundary
./scripts/smoke --controller
./scripts/smoke --input
```

`--rpc`はproduction json featureだけのメモリ内確認です。他の4つは隔離したRust/Node試験用子プロセスで、値・error/reset/停止・queue・実IO・終了を確認します。source由来の旧JSON bytesとの一致を合格条件にしません。

現時点のNoServicesはext.features/ext.panesだけを広告します。端末互換profile/旧toolsは削除済みです。製品serverの起動・管理HTTP・現在paneのread-only連携は[host](extensions-host.md)を参照してください。業務サービス、Vue/TUIの拡張管理画面、正式性能・他OSの検証は後続です。別プロセスはOS sandboxを意味しません。

旧ECMAScript値正規化のjson_values module/feature、ryu-js依存、専用oracleは削除済みです。native RPCとJSONは標準Valueを直接利用します。

無効化状態は[native state](extensions-state.md)へ切替済みです。

config/approval/launchもnative登録/承認型へ直接切替済みで、旧export/featureとimplicit command起動は解除しました。

未使用の旧config/approval/raw_json sourceと拡張専用oracle/generatorも削除済みです。通常のflow/環境試験は手製native入力で確認します。
