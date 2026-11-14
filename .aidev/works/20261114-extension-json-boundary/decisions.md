# 決定記録

## D1: 設定store後はJSON値/応答境界を閉じてhost結線へ進む
- 背景: extension-config-approvalが864e45aでlocal deliver。142tests/外部10smoke/最終製品review0、追加工程記録nit1は修正/再点検0。request.paramsは未正規化という既存公開契約が残る。
- 決定: full/autonomousの独立workでJSON値と応答を実装し、親T4のcontrollerへ渡す。requirementsの事実は原典ExtensionProcess.send/ExtensionHostの応答構築/extension.ts型をrootが直読した範囲に留め、researchで数値/資源予算/候補を調べる。
- 理由 / 代替案: 大きなhost service群と一括にせず、境界を原典と比較できる単位にする。JS拡張Node据置き/他処理Rustという利用者方針を変えない。
- 影響: 途中push/PR/squash/rebaseなし。起動controller/実routingを完了扱いにしない。charter.mdは存在しないためgoal紐づけは不要。人間の方針判断が必要な事案は現時点なし。

## D2: RawValue検証後の構造索引＋反復walkerを採る
- 背景: F8で現Nodeは131072段も成功。既存子RawValueを全階層で繰り返す案はF9で二乗scan、serde Value等の再帰treeは孤立UTF16/非有限/深さで契約差がある。
- 決定: RawValueで構文を検証した後だけ、文字列を飛ばしてcontainerの開始/終了を索引する。索引から借用spanを得てarrayを逐次処理、objectはkey/last-wins/作成順のmetadataだけを共有arenaへ置き、反復walkerで出力する。構文validatorやJS実行基盤は自作しない。
- 理由 / 代替案: recursive treeと二乗再scanを避け、未知deep/duplicate/key順を有限領域で扱う。浅いdepth拒否だけで済ませる案は現Nodeとの差が大きいので採らない。
- 影響: default入力4MiB/出力8MiB、scratch reservation64MiB、work units512Miを設計値とする。実RAM/allocator overhead/他queue込みとは別。予算超過は固定errorで全出力を破棄し、上位hostが拒否/停止する。追加拒否差は明記する。ryu-js=1.0.3 safe APIをoptional featureで採用し、非有限はnullへ。

## D3: 応答なしの例外と既定容量を明確化
- 背景: design点検should1/nit1で、idなしresponseの表現がbad_lineと衝突し、16MiBがcustom Limitsにも一般化されていた。
- 決定: idなし抑止はsuccess/failureだけ、bad_lineは非対応ext.errorの例外。16MiBは既定Limitsでの二つの出力保持と明記する。RawValue text検証のnesting scratchはmax(8,input bytes)を先にworst-case計上して解放する。
- 理由 / 代替案: 外枠のerror通知と対応応答の責任を混同せず、変更可能な予算の実値を誤って固定化しない。検証前にもheap上限の根拠を与える。
- 影響: API/原典互換の方針は不変。再点検へ。

## D4: wire正規化とhandler内の値を区別し、応答側入力枠を分ける
- 背景: F2/F5ではJSON.parseの非有限数はhandler内ではNumberのまま、JSON.stringify時にnullとなる。入力NDJSON4MiBと、backendが作る最大8MiBの応答値も同じ上限ではない。
- 決定: NormalizedJsonはwire表現であってhandlerの権限/型検査用JS値ではないと明記する。native handlerはRawJsonのlast-wins/UTF16とf64（非有限含む）を解釈し、wire出力/forward時に正規化する。数値semantic helperを用意する。Limits::outbound()は入力8MiB/出力8MiB-1/scratch64MiB/work512Miとし、replyの既定profileに使う。
- 理由 / 代替案: null化したwire表現でnative schemaを検査するとInfinityとnullを取り違える。4MiB入力枠を応答へ流用すると原典で送れる6MiB等の結果を拒否するため。
- 影響: design再点検2roundは消化済み。rootの原典照合によるこの具体化はarchitecture doccheckと最終reviewへ渡す。方針変更の人間判断は不要、既存の通信互換を維持する補正である。

## D5: outbox実装アンカーの修正
- 背景: research A2のflow.rsは既にdirectory構成で、直読時にファイルが見つからなかった。
- 決定: flow/mod.rsとflow/outbox.rs（enqueue/StopRequired/LF）を主担当が検索/直読し、T3でこの契約へ接続する。
- 理由 / 代替案: 古いアンカーを根拠に重複queueを作らない。
- 影響: codingのunplanned lookup 1として記録。製品の流量規則は不変更。

## D6: replyの既定profileと共有予算をAPIへ具体化
- 背景: generic Limits::defaultはincomingなので、そのままreplyの既定引数と誤認すると4MiB超の正常な応答値を拒否する。部品ごとに独立work/output枠を与えると合計が上限を超える。
- 決定: success/failure/bad_lineはoutbound profileを使う無指定版、*_with_limitsは明示調整版とする。部品ごとに残る出力/workだけを渡し、連結分のcopy workも合算する。固定JSON構文部分を先に枠から差し引き、pieces合計と完成行を照合する。完成payloadにLFは保持せずRequiredでOutboxへmoveする。
- 理由 / 代替案: 既定経路を安全にし、部分文字列の重複保持も既定最大16MiB内に収める。parts配列は固定stack、別heap queueを作らない。
- 影響: protocol Limits::validateを公開し、native UTF8用quote_textを同じemitterで追加。T3共有module対象へmod.rsのこの薄いAPIを追加する。idなしsuccess/failureは無作業でNone、不正行ext.errorは生成するというD3の区別を維持。

## D7: 原典handleの例外class依存を出所へ追加
- 背景: body不変extractしたhandleはRpcError/failを参照する。RpcErrorの所在は当初A3に明記されておらず、protocol/srcを検索してerrors.tsを発見した。
- 決定: 主担当がerrors.tsのRpcError classとExtensionApi内failを直読し、型消去だけでwrapperへ取り込む。原本/class/function/method/wrapper各hashをfixtureへ記録する。
- 理由 / 代替案: 例外分類を推測してoracleへ再実装しない。wrapperはrun/Outcome/throw/log/send/stopだけを供給し、server entrypointをimportしない。
- 影響: unplanned lookupはD5と合わせ2。90 response/9 notification casesにraw数値id/-0/2^53丸め/孤立UTF16/undefined/null/例外を含める。handler例外分類の本実装は上位dispatcherに残し、このworkはwire builderを検証する。

## D8: ローカル着地と上位hostへの継続
- 背景: 全156tests/外部11smokeと独立最終review0を通過。利用者はtaskごとcommit/全完了までpushを保留して履歴維持するよう指示済み。
- 決定: 実装task4commitをそのまま保ち、今回の検証記録をlocal commitする。remote/trackerなしのため外部PR/issue検査を省略。依存元864e45aに未実装だった境界として通常着地する。
- 理由 / 代替案: 親T4はrouting/controller/restartが残るため完了にせず、次workで起動認可・scope/runId/epoch・再起動を進める。元source/live/stateは変更しない。
- 影響: requirements AC4件とtasks5件はこのwork範囲のみ完了。親全体完了や性能削減率を主張しない。
