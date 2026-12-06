# 拡張アプリの現在APIと実行基盤

バックエンド、Rust／Node SDK、semantic CLI、Vueのアプリ／追加ビュー操作を提供する。現在の認証・API・CLI・配信Vueを通した実Rust／Node拡張の結合を検証した。既存Node版の保存形式や初回移行を読む経路は持たない。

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

change.kindはcreate、set_perspective、add_view、remove_view、move_view、set_project、close_pane、close_tab。expected_revisionは現在のcatalogのsource_revisionを用い、選択確定時に実接続・実run・宣言・対象を再確認する。競合時は現在値を読み直して利用者の意図を確定する。project_dirは絶対pathまたはnullで、set_projectでもfield省略を認めない。

createはworkspace_id、label、selectionを指定する。アプリ専用paneと、利用者が作業する通常の端末paneを同じ操作で作る。アプリpane自体にPTYは付けない。作業端末は指定されたproject_dirを優先し、なければワークスペースの作業フォルダから起動する。指定projectが利用不能な場合は作成を拒否する。結果のpane_idはアプリpane、作業端末は保存したタブのfocused_pane_idで識別する。

set_perspectiveはtab_idとperspective（appまたはterminal）を指定する。作業端末を起動し直さず、作業focus・zoomと独立に表示モードを保存する。拡張が停止中でも切り替えられる。明示的なアプリ表示モードを持つタブで最後の作業端末を閉じると、アプリpaneとタブも閉じる。

targetは全field必須のobject: kind（workspace／tab／pane／instance）、id、instance_id（未指定ならnull）。idとinstance_idは完全UUIDまたは4文字以上の正規の先頭部分。一意に定まらない対象は拒否する。呼出側にownerやrunを指定させず、現在bindingと実稼働登録から配送targetを作る。

## 操作と結果

作者はapp.registerで最大32操作を公開し、actual key／version／changedを受け取る。app.call eventへのapp.resultは実run・対象・enqueue済み記録で検査する。paramsはobject、encoded64KiBまで。schema解釈と業務入力検証は作者が行う。公開schemaと作者結果はHTTPではinput_schema_json／result_jsonのJSON文字列として渡し、64bit整数をJavaScript Numberへ暗黙変換しない。

call_id／operation_idは呼出側が生成するUUID。同じsession・同じID・同じintentの受付再確認では再配送せず、別intentは409。known結果入口は読み取り専用で、別sessionや別domainの結果を取得できない。通信断後に新しいIDで自動実行を繰り返さず、同じIDの結果を確認する。

結果にはoperation_id、domain、status、effect、delivery、cleanup_incomplete、error、result_json、author_errorがある。statusはqueued／running／succeeded／rejected／uncertain。effectはnone／enqueued／applied／unknown。作者の失敗でもenqueue済みならeffect=enqueuedで、未実行を保証しない。保存後cleanup失敗や結果不明を成功・未実行に丸めない。

構成結果のupdatedはtrueとfalseのどちらも返す。falseは指定した値がすでに選ばれており、値の変更が不要だったことを示す。

全記録最大32、runの未終端8、session受付20件/秒、受付期限30秒、終端保持5分。未終端・実保存中は追い出さず、満杯では受付を拒否する。caller切断後も受付済み保存と回収を所有する。実stdin queueへ一度入ったかを作者完了と区別し、Full再試行では固定targetを再検査する。

対象閉鎖・anchor変更・project条件失効・停止・logout等では待機操作を失効させる。未送信はnone、送信済みの結果不明はenqueuedを保持する。app由来displayは既存display ownerが本文・frame・購読を回収し、無関係の通常displayを閉じない。サーバ停止では所有worker／期限／保存をjoinする。

## 確認範囲

現在の検証はLinux／Chromiumでのブラウザ117件と、実Rust／Node SDK・Server・session／ConnectionGrant・Hub保存・実CLI・配信Vueを通す結合2件を含む。内部のliteral NDJSON作者peerやprovider closureの契約試験は、実IPC／画面結合の証明とは区別する。通常保存と再起動、実行の停止・再開、7固定配置、遅い閉鎖通知後のフォーカス保持も確認した。証拠は `.aidev/works/20261116-native-plugin-applications/test-result.md`。他OS、正式PSS／CPU／latency、artifact／task／desktop連携は未完了。拡張の別プロセス化はOS sandboxではない。


## semantic CLI

SODA_SESSIONに現在ログインしたsessionを設定し、verified HTTPSまたはloopback HTTPを使います。呼出は一度だけ送信し、CLIが自動でmutationや結果pollを繰り返すことはありません。

```sh
sodactl plugin operations KEY --pane PANE_PREFIX --url https://host:port --ca-file /absolute/ca.pem
sodactl plugin operations KEY --pane PANE_PREFIX --instance INSTANCE_PREFIX --url https://host:port
sodactl plugin call KEY increment --instance INSTANCE_PREFIX --params '{"amount":1}' --url https://host:port
sodactl plugin call KEY echo --instance INSTANCE_PREFIX --params '{"max":18446744073709551615}' --operation-id CALL_UUID --url https://host:port
sodactl plugin operation CALL_UUID --url https://host:port
```

KEYは現在登録のopaque key、PREFIXは正規UUIDの4文字以上の一意な先頭部分です。primary targetはpane／tab／workspace／instanceの一つ。pane／tab／workspaceには追加の--instanceで絞れます。callの--paramsは必須object、raw JSON64KiB以内です。--operation-id未指定なら一度生成し、入力確定後のエラーにもoperation_idを残します。成功・エラーともJSON、正常な結果読取のexit0は作者の業務成功を保証しません。エラーはstderr、入力不正exit2／認証拒否exit3／その他失敗exit1です。受付202のstatusがqueuedでも作者完了とは呼びません。

送信を試みた後の切断・timeout・不正応答・HTTPエラー（4xxも含む）はeffect:unknownを保持します。受付後に認証が失効することもあるため、HTTP statusだけを未実行の証拠にしません。実recordが返る場合はそのstatus/effectを示します。同じIDでplugin operationを実行して結果だけ確認してください。known IDの読取が認証や送信前に失敗した場合も、参照先のeffectはunknownとして返します。not_foundでも保持期限後や別sessionであれば未実行の証明にはなりません。結果が不明なまま新IDで自動再送しません。返答のschema/result_jsonはopaqueなJSON文字列として出力し、作者本文を固定診断へ貼りません。

複数instanceで409になった場合、CLIは現在stateをread-onlyで確認し、複数の候補があればcandidate_instance_idsを返します。これは後から読んだ現在値のヒントで、失敗した受付時点の対象や実行権限の保証ではありません。自動で対象を選び直さず、利用者が完全なinstance IDを指定します。localのplugin pack/install/list/enable/disable/removeとは別入口です。

## ブラウザの入口と統合確認

既存Vueを採用する候補画面では、タブの［＋］→「タブの種類」からアプリを作り、［作業画面］／［アプリ画面］で切り替える。［＋作業ビュー］から追加し、表示のメニューで配置変更、タブのメニューで削除する。実アプリのbindingと現在の実行に一致する本文だけを出し、作業端末のDOMとプロセスは切替後も維持する。アプリが前面の間は背面端末への入力・サイズ変更を停止する。候補画面の通常配布への切替と正式な全体検証は `.aidev/works/20261205-native-web-design-parity/` で継続中。

下記の「アプリ/ビュー」と統合試験の記録は、切替前の再構成画面についてのもの。候補画面の受入証拠と混同しない。

ブラウザの「アプリ/ビュー」から現在の候補、明示的なプロジェクト、追加ビューの表示先/配置、instanceの公開操作を選び、確認後に一度だけ実行する。現在のmain名/mobile名と追加instanceのUUID由来の表示名に一致する面だけを描画し、通常パネルと重複して描画しない。停止中や未提供は理由を表示する。端末の起動はアプリの代わりにならない。

`./scripts/smoke --apps`は現在のapp値/実runtime、Rust/Nodeの実SDK stdio例、CLIのTLS契約、隔離したnative server＋実認証＋CLI＋配信Vueの統合試験を実行する。`web/apps-integration.config.ts`でRust/Nodeそれぞれを起動し、プロジェクト要件、7固定配置、可視操作とsemanticの共通処理、u64、通常保存/再起動とUUID、実run停止/再開、閉鎖を確認する。テストはprivate stateとportで動作し、実利用中の資格情報やserverを使わない。単独表示fixtureのfake transportをこの統合確認の代わりにはしない。

TUI/desktopのアプリ表示、自由D&D/resizeはこのWeb機能の対象外。OS別の正式性能測定も別途必要で、この動作試験から資源の削減量を推定しない。

main/追加ビューも通常表示と同じ描画予算を共有し、同じpaneでpanelは4面、bandは2面まで。設定したview bindingの件数とは別の上限で、表示の提供自体を保証するものではない。複数配置の試験もこの上限内で同じinstanceを動かす。
