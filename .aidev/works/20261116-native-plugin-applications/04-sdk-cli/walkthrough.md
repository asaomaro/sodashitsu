# current SDK / semantic CLI の変更経路

## 同じAppCall契約
Rust decoderは既存pure apps::AppCallを検査し、Event::app_callから型付き値を取り出す。Node wireも同じfields/UUID/byte/depth/nodeを検査する。現在hostの受信byte範囲を検査し、公開appCall(event)は再encodeで別サイズを数えず、検査済みimmutable DTOを返す。外部手作りeventはsafe exact-codec copyを検査する。Nodeはgetter/proxy/toJSONを実行しない。値DTOは許可の証拠ではない。

## 作者の共通処理
Rust/Node app例はapp.registerのactual key/versionとext.panesの現在bindingからmain/UUID viewを描画する。visible actionはcurrent display id/version、semantic callはactual run/key/version/instance/anchorを照合し、incrementは同じcounter更新へ進む。表示更新後にapp.resultを返し、部分効果があれば作者errorでも未実行を保証しない。u64はRust Value/Node BigIntで保持し、stdioにはSDK NDJSONだけを書く。

## CLIの入口とtransport
mainはplugin operations/call/operationだけをnetwork consumerへdispatchし、既存local package管理へ混ぜない。strict入力は現在key/name/prefix・単一primary target/任意instance絞り込み、native paramsと任意known UUIDを検査する。入力確定後の生成IDは一度だけ保持する。

既存clientからURL/owned CA/verified TLS/no proxy/redirect/retry/bounded bodyを共用し、実cookieで単一POSTする。screen接続やpane.sockの拡張は無い。listはCallTargetとKEY/prefix、operationはID/domain/状態/効果/配送/結果JSON文字列を検査する。HTTP statusと単一content-type、encoded応答上限も確認する。

## 結果不明
callの送信前の明確な失敗と送信後の不明を区別する。known読取は参照先の効果を知る操作なので、読取自体が非mutationでも失敗をnoneにしない。404/認証失効/通信断/不正応答/送信前CA失敗もunknown＋同IDを保持する。自動でcallや結果pollを繰り返さず、利用者が同じIDの結果だけ読み直す。

409時の候補ヒントは現在stateを読み、現在一致するinstance UUIDだけを返す。受付時の対象や実行権限を再構成したふりをせず、選び直し/再送はしない。

## 証拠と残範囲
SDK36/Node48/CLI52＋実stdio2＋literal TLS1=139unique、21selected single-policy negatives、重要taskcheck4（T4known-read must修正R2含む）。test-result/review/raw/restorationに根拠。Node別版・再実行・補助greenを加算しない。committed独立targetのrelease smokeとfresh finalを別途記録する。

この子は作者stdioとCLIのliteral HTTP/TLS契約を確認する。05のVue表示と、親の実SDK/native Authority/API/CLI/servedVue全結合を代替しない。旧Node移行readerや互換shimは追加せず、他OS/正式資源/残native業務は上位へ残す。

正式review R1でRust app.callの元line上限漏れを指摘され、現在branchへ共有CALL_BYTES検査を追加。exact70KiB/+1回帰、修正前FAILED/exact復元とRust全36/実例を確認し、正式差し戻しを経て修正差分のR2へ進む。

親D4でactual runtimeのqueue受付→Journal.get/caller再検査順を一次確認し、HTTP4xxも受付後に返り得るため、CLIのpost-attempt HTTP失敗はunknownへ統一した。実recordのeffectとpresend入力/CA失敗の区別は保持する。CLI全52/全9 HTTP status回帰、修正前FAILEDと単一保護negative/exact復元、独立target HTTP12/TLS1のGOを確認。固有139のまま、negative22へ更新。taskcheck上限をresetせず正式修正review R3で受け入れる。
