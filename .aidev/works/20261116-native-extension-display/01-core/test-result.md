# テスト結果: 表示coreとhost接点producer

## T1 開発中の検証
新pure crateのcurrent command/target/ID/format/name/title/size/TTLとbyte/node/depthを検証した。11契約test＋positive doc1/compile-fail2の14 unique passed / 0 failed / 0 skipped。最終codeのcommand/outputは`t1-positive.txt`。clippy全target -D warnings、root fmt -- --checkも通過。実Model/server/画面はまだ実装/結合しておらず、この結果で受入しない。

public Value経路もencoded budgetを数え、escapingを含むdata上限とi64/u64精度を守る。ID/Setにunchecked Deserializeを公開しない。Content/Title/Action/DataのDebugへ本文・題・操作値を出さない。空本文は正規の文字列として許し、空name/formatやnullable optionalを救済しない。

初回はduplicate keyをLimitへ誤分類した。既知のnative JSON Error enumをrootが直読してDuplicateKeyをInvalidへ訂正し、未使用の重複test準備ループも削除した。修正前の指定testを実rebuildして失敗を保存した（`t1-initial-error-classification.txt`）。その後の負対照でも同じ一箇所だけ戻してFAILEDを再確認した。

```text
test duplicate_keys_invalid_utf8_and_oversized_encoded_requests_are_rejected ... FAILED
assertion `left == right` failed
  left: Limit
 right: Invalid
test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 10 filtered out; finished in 0.00s
```

## T1 負対照
他edit/build/独立点検を止め、保護一箇所ずつ除去→実cargo rebuild/test→指定FAILEDとexit101を確認→finallyでexact bytes/SHA256復元した。4件のrawは`t1-negative-*.txt`、復元source/test/SHA256は`t1-negative-restoration.json`。復元後に全14とclippy/fmtを再実行した。

|保護|失敗した契約|
|---|---|
|canonical UUID|canonical_non_nil_identity_and_target_cannot_adopt_aliases|
|本文UTF8 byte上限|utf8_content_budget_is_bytes_and_title_budget_is_scalars|
|JSON escaping込みdata上限|send_preserves_null_integer_precision_and_escaped_byte_limits|
|duplicate keyの誤り分類|duplicate_keys_invalid_utf8_and_oversized_encoded_requests_are_rejected|

## consumerへの引継ぎ
Dataのnative integerとVue safe-integerの境界で追加一次照合1回（decisions D2）。data_json envelopeとframeの標準reviver sourceを仕様へ具体化した。Chromium153のabout:blank小試作は`t1-browser-json-probe.cjs/txt`。これは技術的接点の確認で、上記14件や製品browser受入へ加算しない。Node SDKのNode専用codecをbrowserへそのままimportしない。他OS/正式資源測定/実serviceは未検証。

## T2 開発中の検証
owner・pane・面ID/version・現在本文のModelを追加した。新規ID/更新version、異なるownerの同名拒否、global64/32MiB・owner32枠/16面/8MiB・pane panel4/band2、monotonic TTLとUTC表示時刻、scope/pane/run/policy回収、entropy/overflow失敗の非破壊性を検証した。Model11＋entropy単独1を追加し、T1と合わせ26 unique passed / 0 failed / 0 skipped。`t2-positive.txt`に全test/clippy全target -D warnings/root fmt -- --checkの生出力。

Arc snapshotの旧本文は現在容量から外れるが、既に渡した読み手から取り戻す保証ではない。後続Brokerでは実読み手permitを別途制限する。TTL経過時はlist/observeが即非表示にし、expireで現在保持分と通知を回収する。後続Brokerは最短deadlineでsweepを所有する。run枠は最後の面のcloseでは外さず、run停止だけで回収する。T3のrateはまだ追加していない。

所有者照合・owner byte上限・TTL境界・script policyの4保護を一箇所ずつ外し、実rebuildして対応testがFAILED/exit101になることを確認した。各回exact bytes/SHA256復元後にpositive全26と静的検査を実施。生の失敗出力は`t2-negative-owner.txt`・`t2-negative-quota.txt`・`t2-negative-ttl.txt`・`t2-negative-policy.txt`、復元SHAと指定testは`t2-negative-restoration.json`。server/画面の結合や正式資源測定の代わりにはしない。

## T3 開発中の検証
runの固定32枠へset/byte/sendの整数token bucketを付け、close/新版/同じ登録の再確認でresetしない契約を実装した。ActionRateは接続leaseが所有し、view再登録で作り直さない接点として提供する。任意name/未知ownerの失敗でbucketを増やさない。setの件数とbyteはcopy上でまとめて検査し、拒否によって一方だけtokenを失わせない。既存容量試験はrateを消費し尽くさない仮想時刻へ変更した。

PreparedSend/PreparedActionは検査済みdataと現在metadata/operationを保持するだけで、実recipient数やtransport成功を返さない。current_send/with_current_actionが配送直前のversion/owner/TTL/policyを再確認し、callbackは最大一回。実Registry/document/grant/prepared frame/mailbox/接続leaseへの結線は後続task/子で行う。

rate単独3＋delivery6を追加し、計35 unique passed / 0 failed / 0 skipped。`t3-positive.txt`は全test/clippy全target -D warnings/root fmt -- --checkのraw。5負対照（set token・byte token・send token・current version・action owner）は一箇所だけ除去して実rebuild/指定FAILED/exit101を確認し、exact bytes/SHA256復元後に全positiveを再実行した。生の失敗は`t3-negative-*.txt`、復元情報は`t3-negative-restoration.json`。

## T4 開発中の検証
Weak ControllerLinkのpublish_snapshot/owned_eventは本体と同じShared処理を使い、user数を増やさず、workerだけSharedを保持した最後のuser解放後も拒否する。初期epoch0だけ開始前のsnapshot bootstrapを許し、Controller経由の停止後公開は同一Registry lock内で拒否する。既存pure Registry.publishは試験/Authority構築用として変更しない。owned_eventは既存通りcallerのAuthority guard内から呼べ、再度Registry lockを取らない（実配送前scope検査はpump）。

with_pane_bindingは実paneに属するWorkspaceのid/cwd/project_dirとscope/optional allowを一つのRegistry lockで検査し、callbackまで保持する。新5件と既存を含め70 unique（lib38/model12/runtime20）passed / 0 failed / 0 skipped。`t4-positive.txt`に全70・clippy全target -D warnings・registration-only minimal check・root fmtのraw。開発初回の新unit fixtureでworkspaceIdを省いてInvalidSnapshotになったため、現行Snapshot仕様に合わせて準備データを訂正した。製品のvalidationを弱めていない。

4負対照（binding照合、weak user拒否、停止後公開拒否、callback中lock保持）は一箇所ずつ外し、実rebuild・指定FAILED/exit101・exact bytes/SHA256復元を確認した。`t4-negative-*.txt`と`t4-negative-restoration.json`。本体の既存20実process runtime testも復元後に通過。actual Hubの同期公開は後続02/親に残す。

## T5 開発中の検証
OwnedEventを現在UUIDのdisplayId/version（actionはoperationIdも）必須へ直接更新した。旧rev/旧shape/unknown key/不正action/dataを拒否し、閉鎖のout-of-scope再構成は検査済みtargetと有限metadataだけを使う。共有core limitsをcontroller featureのoptional依存で利用し、NoServicesは未提供のwait/高度layoutを広告しない。

Ports.send_owned_actionは既定staleで、pumpはRegistry guard内で呼ぶ。providerが実document/Model lock内で現在targetを検査してtransport callbackを呼ぶ契約。pumpはcallbackが誤って複数回呼ばれても実transport受付を一回だけにし、providerが受付せず成功を申告しても受理しない。staleは当該actionだけdiscard、run停止にしない。既存scope回収/closedの通知経路は維持する。

core Modelを使うCurrentPorts fixtureでpositive/Full→更新/version取消/policy off/default拒否/実Closed/最大一回を検証した。新6件、計64 unique（lib44/runtime20）passed / 0 failed / 0 skipped。`t5-positive.txt`は全64・clippy全target -D warnings・registration-only minimal check・root fmtのraw。5負対照（event version、action data budget、current provider検査、transport最大一回、実受付必須）は一箇所除去・実rebuild・指定FAILED/exit101・exact bytes/SHA256復元後に全positiveを実行した（`t5-negative-*.txt`/`t5-negative-restoration.json`）。actual Broker/HTTP/WS/画面への結線は後続02以降であり、fixture成功を実service受入へ代用しない。

## 正式test / T6の単独契約判定
committed外部worktree `5813541313a5000a92c4abd74bfd19624d180abc` の独立target/releaseでpure display35（unit4/delivery6/model11/wire11/doc3）とhost76（lib44/controller_model12/controller_runtime20）、計111 unique passed / 0 failed / 0 skipped。再実行・負対照・開発中の同一testは重複加算しない。実行コマンド/結果全文は`t6-external-smoke.txt`。全consumerのworkspace/all-target/all-feature compileは`t6-consumers.txt`、registration-only normal依存treeからdisplayが外れることも`t6-minimal-tree.txt`で確認。clippy/fmt/minimal compileは最終productと一致する`t5-positive.txt`。

AC1/AC2/AC5/AC6/AC7のうち本producerに割り当てたstrict current値・所有/有限性/TTL/rate・script既定無効/回収・同期guard/weak link・current event/実受付cutoffの単独契約はpass。これを実Brokerや全親ACの受入へ広げない。家族の全13ACは親が結合検証する。

## 失敗の証跡
正式testラウンドでは失敗が発生していない。開発中に判明した分類/fixture準備の誤りは上記T1/T4に記録。境界の負対照22件（T1=4/T2=4/T3=5/T4=4/T5=5、合計22件）については各rawとexact復元記録を参照。負対照の指定FAILEDとexit101は成功件数へ加算しない。

## 起動確認（smoke）
`aidev smoke`で同じcommitted外部worktree/独立targetの上記2test入口に加え、`./scripts/smoke --controller`から実process controllerを起動。GO/exit0。証跡`t6-external-smoke.txt`、環境/HEAD/config exact復元/前後cleanは`t6-external-smoke-env.json`。恒久21smoke設定のexact bytesを復元し、SHA256 `169880a85d393020b5ee6a7139f006a8c6b7481fdb670e2092952d891cc4d71c`一致。子smoke記録はaidevが親に集約する。この子は新しい製品subcommand/HTTP/asset入口をまだ追加しないため、恒久入口の追加はactual consumer/親へ残す。

```text
controller smoke: 2 explicit runtimes; hello, panes, features, errors, restart, screen-only disable and shutdown passed
smoke: pass (exit 0, 3 本)
```

## 未検証の穴（skip / 環境不足）
- actual Hub同期公開/old watch撤去、Broker/現在grant/Preferences IO/journal、実body permit/prepared frame/WS ACKとlease ActionRateは02-runtime。
- 固定frame/CSP/無害化/MessageChannelとserved Vue/実SDK結合は03/04と親。
- 全21smoke/全58既存browserに新表示受入を加える統合検証は親。CLI/TUI/高度配置/その他serviceは全体の後続task。
- 他OS・実LAN・正式PSS/CPU/latency測定は全体の後続。skip0は本111件のrunnerだけを表し、未提供の機能を検証済みとしない。

## review R1差し戻し: bidi制御拒否の補完
修正前の新testを実rebuildし、U+061Cが受理されてFAILED/exit101になることを確認した。全文`r1-bidi-before.txt`。

```text
test title_rejects_all_bidi_controls_but_allows_normal_rtl_and_joiners ... FAILED
assertion `left == right` failed: U+061C
  left: Ok(Title { bytes: 4 })
 right: Err(Invalid)
test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 11 filtered out; finished in 0.00s
```

3文字を補った後、全12文字拒否/通常RTLとjoiner許可の回帰を含むcore36 uniqueとclippy/fmtが通過した（`r1-bidi-positive.txt`）。同保護だけ除去して指定FAILEDを再確認し、exact bytes/SHA256を復元した（`r1-bidi-negative.txt`/`r1-bidi-restoration.json`）。この修正分を加え負対照は計23件。上記111件/外部HEAD5813541はR1前の証跡で、修正後の正式受入は次の再testで記録する。

## 修正後の正式test / 外部smoke再確認
committed外部worktree `356fd1e0d40221bf2e6ab8c26c449fd602a511a3` /独立target/releaseでcore36＋host76＝112 unique passed / 0 failed / 0 skipped。修正による実rebuildを行い、同じ3入口のaidev smokeはGO/exit0。全rawは`r1-bidi-external-smoke.txt`、実HEAD・config exact復元/同SHA・外部前後cleanは`r1-bidi-external-smoke-env.json`。正式受入の最終件数は112とする。未結合の穴は上記から変わらない。

```text
controller smoke: 2 explicit runtimes; hello, panes, features, errors, restart, screen-only disable and shutdown passed
smoke: pass (exit 0, 3 本)
```

子review承認後の`aidev verify 20261116-native-extension-display/01-core --strict`はOK。カーソルは02-runtimeへ自動前進した。
