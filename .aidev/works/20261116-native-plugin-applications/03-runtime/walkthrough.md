# actual app runtime の変更経路

## 境界
01のpure値/typed AppCallと02の唯一のcurrent domain/Hub/Sourceを接続した。アプリ専用の永続台帳やEntryコピー、初回移行readerを増やしていない。SDK/CLIは04、main/追加view Vueは05、全結合は親で受入する。

## 構成保存
実session＋同sessionのConnectionGrant→bounded ConfigRequest→Hub queue permit→single Journal受付→実Hub workerがRegistry→現在Source→Model→Journalの順で選択確定。現在宣言/run/digest/revision/grantが合う場合にpure AppEdit→owned保存→Source公開へ進む。actual replacement/cleanup/errorをAppReportへ保持し、caller取消や期限でも保存完了を失わない。通常topology/workspace削除でapp/viewの認証経路を迂回できない。

## semantic操作
実session→現在domain上の一意対象→実admitted private context/run/登録版→immutable intentをsingle Journalへ受付→guard外でtyped event queueへ。pumpの最終試行でRegistry→Source→Model→Journalを再検査する。Fullなら同じ対象で再試行し、実stdin enqueueをAcceptedとした時だけrunning/enqueuedへ進む。作者返答はその実run/対象/記録を確認し一度だけ終端にする。登録置換は未送信を失効、送信済みは旧版に固定したまま返答可能。

## 失効と停止
weak Source/status ownerが現在pending targetとcontext stampを照合する。対象閉鎖/reanchor/project不成立/停止/logoutでqueuedはnone、sentはenqueuedの不明を保持する。display.set時に現在instanceの参照だけを既存display ownerへ記録し、失効したfaceのmodel/body/frame/購読を正規回収する。通常faceは維持。owner dropはNotifyで待機を起こし、通常停止では保存/worker/Journalをjoinする。

## HTTP
六つの固定POST入口の同じpolicyで本文収集前の実権限と上限を決め、handlerでも再確認する。semanticには偽screen不要。encoded/未知app POSTを別名へdecodeして実行しない。known IDは同session/domainの読み取り専用。raw schema/result JSONは文字列で渡してu64を保持する。docs/app-runtime.mdに現在手順と未結合範囲を記載した。

## 根拠
test-result.md、各taskのraw positive/negative/restoration、review.md。trusted providerのFull契約と実NDJSON peer往復、親の実Rust/Node SDK全結合は異なる検証として扱う。全体資源削減は正式測定後に判断する。
