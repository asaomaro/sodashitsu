# 拡張アプリの現在APIと実行基盤

現在はバックエンドの実装段階。完成SDK／sodactl／Vue導線の受入は後続工程で行う。既存Node版の保存形式や初回移行を読む経路は持たない。

## 認証と入口

すべてPOST、Content-Typeはapplication/json。通常のログインで得たsoda_rust_session cookieを使用する。Host／Origin／queryの既存制限も適用する。UIの三入口には同じsessionの実WebSocket接続から得たSoda-Connection-Idが必要。semantic操作の三入口はsessionだけで利用でき、CLIのために画面接続を偽装しない。

| 入口 | 必須入力 | 本文上限 | 権限 |
|---|---|---|---|
| /api/v1/apps/catalog | workspace_id | 1024 byte | session＋接続 |
| /api/v1/apps/change | operation_id, expected_revision, change | 16 KiB | session＋接続 |
| /api/v1/apps/operation | operation_id | 1024 byte | session＋接続 |
| /api/v1/plugin-operations/list | extension_key, target | 6144 byte | session |
| /api/v1/plugin-operations/call | call_id, extension_key, target, operation, params | 70 KiB | session |
| /api/v1/plugin-operations/operation | operation_id | 1024 byte | session |

認証は本文収集前とhandlerで確認する。上記namespaceの未知／percent encoded操作名のPOSTを別名として実行せず、本文収集前に404にする。重複キー／未知field／旧alias／nil UUID／上限超過を拒否する。HTTPの入力予算超過は413、混雑・受付率超過は429（Retry-After: 1）。構成とcallの受付は202であり、保存完了・作者完了の意味ではない。

## 構成と対象

catalogはepoch、workspace_id、source_revision、candidates、instancesを返す。候補のselectionは実稼働runのextension_key／run_id／digest。未承認・停止中の登録を起動する機能ではない。永続bindingはdomainの唯一の状態で、実行中宣言を別台帳へ保存しない。

change.kindはcreate、add_view、remove_view、move_view、set_project、close_pane、close_tab。expected_revisionは現在のcatalogのsource_revisionを用い、選択確定時に実接続・実run・宣言・対象を再確認する。競合時は現在値を読み直して利用者の意図を確定する。project_dirは絶対pathまたはnullで、set_projectでもfield省略を認めない。main appはPTYを生成しない。

targetは全field必須のobject: kind（workspace／tab／pane／instance）、id、instance_id（未指定ならnull）。idとinstance_idは完全UUIDまたは4文字以上の正規の先頭部分。一意に定まらない対象は拒否する。呼出側にownerやrunを指定させず、現在bindingと実稼働登録から配送targetを作る。

## 操作と結果

作者はapp.registerで最大32操作を公開し、actual key／version／changedを受け取る。app.call eventへのapp.resultは実run・対象・enqueue済み記録で検査する。paramsはobject、encoded64KiBまで。schema解釈と業務入力検証は作者が行う。公開schemaと作者結果はHTTPではinput_schema_json／result_jsonのJSON文字列として渡し、64bit整数をJavaScript Numberへ暗黙変換しない。

call_id／operation_idは呼出側が生成するUUID。同じsession・同じID・同じintentの受付再確認では再配送せず、別intentは409。known結果入口は読み取り専用で、別sessionや別domainの結果を取得できない。通信断後に新しいIDで自動実行を繰り返さず、同じIDの結果を確認する。

結果にはoperation_id、domain、status、effect、delivery、cleanup_incomplete、error、result_json、author_errorがある。statusはqueued／running／succeeded／rejected／uncertain。effectはnone／enqueued／applied／unknown。作者の失敗でもenqueue済みならeffect=enqueuedで、未実行を保証しない。保存後cleanup失敗や結果不明を成功・未実行に丸めない。

全記録最大32、runの未終端8、session受付20件/秒、受付期限30秒、終端保持5分。未終端・実保存中は追い出さず、満杯では受付を拒否する。caller切断後も受付済み保存と回収を所有する。実stdin queueへ一度入ったかを作者完了と区別し、Full再試行では固定targetを再検査する。

対象閉鎖・anchor変更・project条件失効・停止・logout等では待機操作を失効させる。未送信はnone、送信済みの結果不明はenqueuedを保持する。app由来displayは既存display ownerが本文・frame・購読を回収し、無関係の通常displayを閉じない。サーバ停止では所有worker／期限／保存をjoinする。

## 確認範囲

現在の独立試験は実Server／session／ConnectionGrant／Hub保存／Controllerと隔離したliteral NDJSON作者peer、および最終送信providerの契約試験。契約closureは実IPC送信の証明に数えない。Rust／Node SDK・実CLI・served Vueの全結合、他OS、正式PSS／CPU／latencyはこの段階では未受入。拡張の別プロセス化はOS sandboxではない。
